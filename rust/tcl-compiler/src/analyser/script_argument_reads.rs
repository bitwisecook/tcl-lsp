// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What a script passed to a procedure reads in that procedure's frame.
//!
//! `proc t {script} {eval $script}` runs its argument where the variables of
//! the call do not exist: `set x 1; t {puts $x}` fails. This module notes the
//! reads of such names while the scopes of the call are at hand, and the W210
//! pass asks whether the procedure may hold the name where it runs the script.

use std::collections::BTreeSet;
use std::sync::Arc;

use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use super::diagnostics::{spellings_of, variables_read_first};
use super::state::Analyser;
use super::types::ProcDef;
use crate::dynamic_names::names_a_dynamic_variable;
use crate::segmenter::SegmentedCommand;
use crate::var_scoping::{is_scope_alias_call, scope_alias_local_indices};

/// The reads of a script that a procedure runs in its own frame.
#[derive(Clone, Debug)]
pub(super) struct ScriptArgumentReads {
    /// The qualified name of the procedure.
    pub procedure: String,
    /// The commands of the procedure that run the script.
    pub runs: Vec<Span>,
    /// Its other commands that may set a variable it does not spell.
    pub unspelled: Vec<Span>,
    /// The variables of the call that the script reads and does not set before,
    /// each with its first read.
    pub reads: Vec<(String, Span)>,
}

/// The variables that a procedure may have where it runs a script argument.
#[derive(Debug, Default)]
pub(super) struct NamesAtRun {
    /// Its parameters, and the names its commands write before.
    own: BTreeSet<String>,
    /// The names it links to the global frame before.
    global: BTreeSet<String>,
}

/// A braced script that a call passes to a procedure, which runs it in its own
/// frame.
#[derive(Clone, Debug)]
pub(super) struct OwnFrameScript {
    /// The qualified name of the procedure.
    pub procedure: String,
    /// The script in the source.
    pub span: Span,
    /// The variables it finds there.
    pub names: Arc<NamesAtRun>,
}

impl Analyser {
    /// The variables that `def` may have when one of its `commands` at `runs`
    /// runs a script argument.
    pub(super) fn names_at_run(
        &self,
        def: &ProcDef,
        commands: &[SegmentedCommand],
        runs: &[Span],
    ) -> NamesAtRun {
        let mut names = NamesAtRun {
            own: def.params.iter().map(|param| param.name.clone()).collect(),
            global: BTreeSet::new(),
        };
        let (Some(registry), Some(last)) = (
            self.registry.as_deref(),
            runs.iter().map(|run| run.end()).max(),
        ) else {
            return names;
        };
        let holds = |outer: Span, inner: Span| {
            outer.start() <= inner.start() && inner.start() < outer.end()
        };
        let in_global_namespace = !def.qualified_name.trim_start_matches("::").contains("::");
        let mut loops = Vec::new();
        let mut written = Vec::new();
        for command in commands {
            let at = command.span.start();
            let head = self.head_identities.head_words(command.name(), at).resolved;
            let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let traits = registry.invocation_traits(head, &args, registry.own_surface_query());
            if traits.contains(Traits::HAS_LOOP_BODY)
                && runs.iter().any(|&run| holds(command.span, run))
            {
                loops.push(command.span);
            }
            if super::diagnostics::destroys_variable(Some(registry), head) {
                continue;
            }
            let words = command.args();
            let binds = scope_alias_local_indices(registry, head, words);
            if !is_scope_alias_call(registry, head, words) {
                let roles = [ArgRole::VarWrite, ArgRole::VarCell, ArgRole::LoopVarList];
                let places = roles
                    .iter()
                    .flat_map(|role| registry.arg_indices_for_role(head, &args, *role));
                let names = places.filter_map(|index| args.get(index));
                let names = names.flat_map(|word| word.split_whitespace());
                written.extend(names.map(|name| {
                    let array = name.split('(').next().unwrap_or(name);
                    (command.span, false, array.to_owned())
                }));
                continue;
            }
            let pairs = registry
                .frame_effect(head)
                .is_some_and(|effect| effect.layout == FrameArgLayout::AliasPairs);
            for index in binds {
                let name = args[index];
                // The call itself shows whether the caller has this one.
                if pairs && index > 0 && args[index - 1] == name {
                    continue;
                }
                let global = traits.contains(Traits::ALIASES_GLOBAL)
                    || !pairs && in_global_namespace && index + 1 == args.len() && index == 0;
                let name = name.rsplit("::").next().unwrap_or(name);
                written.push((command.span, global, name.to_owned()));
            }
        }
        for (span, global, name) in written {
            if span.start() < last || loops.iter().any(|&around| holds(around, span)) {
                let kind = if global {
                    &mut names.global
                } else {
                    &mut names.own
                };
                kind.insert(name);
            }
        }
        names
    }

    /// Whether every `$name` in the source at `span` stands in a script that a
    /// procedure runs where it may have the variable itself (#3820).
    pub(super) fn only_where_a_procedure_has_it(
        &self,
        span: Span,
        name: &str,
        in_procedure: bool,
    ) -> bool {
        if self.own_frame_scripts.is_empty() {
            return false;
        }
        let Some(text) = self.source.get(span.start() as usize..span.end() as usize) else {
            return false;
        };
        let mut reads = spellings_of(text, name)
            .filter(|(_, read)| read.is_some())
            .filter_map(|(at, _)| Some(span.start() + u32::try_from(at).ok()?))
            .peekable();
        reads.peek().is_some()
            && reads.all(|at| {
                let around = (self.own_frame_scripts.iter())
                    .filter(|script| script.span.start() <= at && at < script.span.end());
                around
                    .min_by_key(|script| script.span.end() - script.span.start())
                    .is_some_and(|script| {
                        script.names.own.contains(name)
                            || in_procedure
                                && script.names.global.contains(name)
                                && self.result.global_scope.variables.contains_key(name)
                    })
            })
    }

    /// Whether a script that a call passes to `procedure` reads its `name`.
    pub(super) fn a_passed_script_reads(&self, procedure: &str, name: &str) -> bool {
        (self.own_frame_scripts.iter())
            .filter(|script| script.procedure == procedure)
            .filter_map(|script| self.source.get(script.span.as_range()))
            .any(|text| spellings_of(text, name).any(|(_, read)| read.is_some()))
    }

    /// The variables of the scope around the script `text` at `token` that it
    /// reads before anything in it may set them, where `def` does not name them
    /// itself.
    pub(super) fn reads_of_the_callers_variables(
        &self,
        def: &ProcDef,
        (text, token): (&str, Token),
    ) -> Vec<(String, Span)> {
        let Some(registry) = self.registry.as_deref().filter(|_| text.contains('$')) else {
            return Vec::new();
        };
        let start = token.span.start() + u32::from(token.content_offset);
        let scope = super::scope::innermost_scope_at(&self.result.global_scope, token.span.start());
        let body = def.body_span;
        let body = self.source.get(body.start() as usize..body.end() as usize);
        let (Some(body), Some(written)) = (body, self.source.get(start as usize..)) else {
            return Vec::new();
        };
        if !written.starts_with(text) {
            return Vec::new();
        }
        let mut names = variables_read_first(text, self.lexer_config(), registry);
        names.retain(|name| {
            scope.variables.contains_key(name)
                && def.params.iter().all(|param| param.name != *name)
                && spellings_of(body, name).all(|(_, read)| read.is_some())
        });
        if names.is_empty() {
            return Vec::new();
        }
        let mut commands = Vec::new();
        self.commands_in(token.span, 0, &mut commands);
        if commands
            .iter()
            .any(|command| self.may_set_an_unspelled_name(command, registry))
        {
            return Vec::new();
        }
        let first_read = |name: String| {
            let (at, length) = spellings_of(text, &name).next()?;
            let at = start + u32::try_from(at).ok()?;
            let read = Span::new(at, at + u32::try_from(length?).ok()?);
            substitutes(&commands, read, registry).then_some((name, read))
        };
        names.into_iter().filter_map(first_read).collect()
    }

    /// The commands of `def` but `runs` that may set a variable it does not
    /// spell.
    pub(super) fn unspelled_writes_of(&self, def: &ProcDef, runs: &[Span]) -> Vec<Span> {
        let Some(registry) = self.registry.as_deref() else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        self.commands_in(def.body_span, 0, &mut commands);
        commands.retain(|command| {
            !runs.contains(&command.span) && self.may_set_an_unspelled_name(command, registry)
        });
        commands.iter().map(|command| command.span).collect()
    }

    /// Whether `command` may set a variable of its frame that the text around
    /// it does not spell.
    fn may_set_an_unspelled_name(
        &self,
        command: &SegmentedCommand,
        registry: &CommandRegistry,
    ) -> bool {
        if let Some(def) = self.called_procedure(command) {
            return self.reaches_another_frame(def, registry);
        }
        let at = command.span.start();
        let head = self.head_identities.head_words(command.name(), at).resolved;
        let context = self.analysis_context();
        if context.context().resolve_spec(registry, head).is_none() || expands(command) {
            return true;
        }
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let computed = |index: usize| {
            let braced =
                (command.arg_tokens().get(index)).is_some_and(|token| token.kind == TokenType::Str);
            !braced && (args.get(index)).is_some_and(|word| names_a_dynamic_variable(word))
        };
        let traits = registry.invocation_traits(head, &args, registry.own_surface_query());
        let names = [ArgRole::VarWrite, ArgRole::VarCell, ArgRole::LoopVarList];
        let scripts = ArgRole::ALL.iter().filter(|role| role.carries_script());
        traits.contains(Traits::SOURCES_FILE)
            || registry.frame_effect(head).is_some() && (0..args.len()).any(computed)
            || (names.iter().chain(scripts))
                .flat_map(|role| registry.arg_indices_for_role(head, &args, *role))
                .any(computed)
    }

    /// Whether `def` names a frame other than its own.
    fn reaches_another_frame(&self, def: &ProcDef, registry: &CommandRegistry) -> bool {
        let mut commands = Vec::new();
        self.commands_in(def.body_span, 0, &mut commands);
        commands.iter().any(|command| {
            let at = command.span.start();
            let head = self.head_identities.head_words(command.name(), at).resolved;
            let effect = registry.frame_effect(head);
            effect.is_some_and(|effect| effect.layout != FrameArgLayout::ScriptInCurrentFrame)
        })
    }
}

fn expands(command: &SegmentedCommand) -> bool {
    (command.expand_word.as_ref()).is_some_and(|words| words.iter().any(|&expanded| expanded))
}

/// Whether the read at `read` is one that the command around it, or the
/// expression in it, substitutes: a braced word of another command may run
/// anywhere.
fn substitutes(commands: &[SegmentedCommand], read: Span, registry: &CommandRegistry) -> bool {
    // The span of a command that ends in `${x}` stops before the brace.
    let holds = |span: Span| span.start() <= read.start() && read.start() < span.end();
    let around = (commands.iter().filter(|command| holds(command.span)))
        .min_by_key(|command| command.span.end() - command.span.start());
    around.is_some_and(|command| {
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let mut words = command.arg_tokens().iter().enumerate();
        words
            .find(|(_, token)| token.kind == TokenType::Str && holds(token.span))
            .is_none_or(|(index, _)| {
                (registry.arg_indices_for_role(command.name(), &args, ArgRole::Expr))
                    .contains(&index)
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The W210 names of `call` in a procedure that has an `x`, the same from
    /// the whole document and per item.
    fn absent(helpers: &str, call: &str) -> Vec<String> {
        let source = format!("{helpers}\nproc p {{}} {{\n    set x 1\n    {call}\n}}\n");
        let whole = Analyser::new().analyse(&source, "tcl8.6");
        let items = Analyser::new().analyse_per_item(&source, "tcl8.6");
        assert_eq!(items, whole, "per item, for:\n{source}");
        let from = source.find(call).expect("the call is in the source");
        let found = whole
            .diagnostics
            .iter()
            .filter(|found| found.code.as_str() == "W210" && found.span.start() as usize >= from);
        found
            .map(|found| {
                let span = found.span.start() as usize..found.span.end() as usize;
                source[span].to_owned()
            })
            .collect()
    }

    /// #2551; tclsh 8.6: `can't read "x": no such variable`.
    #[test]
    fn a_script_in_the_procedures_frame_does_not_see_the_callers_variable() {
        for body in [
            "eval $s",
            "catch $s",
            "uplevel 0 $s",
            "puts a; return [eval $s]",
            "if {[catch $s m]} {error $m}",
            "if 1 $s",
            "foreach i {1 2} {eval $s}",
            "eval $s; eval $s",
            "eval ${s}",
        ] {
            let helper = format!("proc t s {{{body}}}");
            assert_eq!(absent(&helper, "t {puts $x}"), ["$x"], "{body}");
        }
        for script in [
            "puts a; if {$x > 0} {puts b}",
            "foreach q {1 2} {puts ${x}}",
            "puts a${x}",
            "puts $x; set x 2",
        ] {
            let found = absent("proc t s {eval $s}", &format!("t {{{script}}}"));
            assert_eq!(found.len(), 1, "{script}");
        }
    }

    /// tclsh 8.6 runs each of these.
    #[test]
    fn a_name_the_procedure_or_the_script_may_set_is_silent() {
        let helpers = "proc putx {} {upvar 1 x v; set v 1}\n\
                       proc put n {upvar 1 $n v; set v 1}\n\
                       proc own s {set x 1; eval $s}";
        for (params, body, call) in [
            ("s", "uplevel 1 $s", "t {puts $x}"),
            ("{x s}", "eval $s", "t 2 {puts $x}"),
            ("s", "set x 2; eval $s", "t {puts $x}"),
            ("s", "foreach x {1 2} $s", "t {puts $x}"),
            ("s", "upvar 1 x x; eval $s", "t {puts $x}"),
            ("s", "putx; eval $s", "t {puts $x}"),
            ("s", "catch {set x 2; eval $s}", "t {puts $x}"),
            ("{n s}", "set $n 2; eval $s", "t x {puts $x}"),
            ("{n s}", "put $n; eval $s", "t x {puts $x}"),
            ("{a s}", "eval $a; eval $s", "t {set x 2} {puts $x}"),
            ("{a s}", "catch {eval $a; eval $s}", "t {set x 2} {puts $x}"),
            ("{d s}", "dict with d $s", "t {x 2} {puts $x}"),
            ("s", "eval $s", "t {set x 2; puts $x}"),
            ("s", "eval $s", "t {putx; puts $x}"),
            ("s", "eval $s", "t {set n x; set $n 2; puts $x}"),
            ("s", "eval $s", "t {if {[info exists x]} {puts $x}}"),
            ("s", "eval $s", "t {own {puts $x}}"),
            ("s", "eval $s", "t {puts {$x}}"),
            ("s", "eval $s", "t {apply {x {puts $x}} 2}"),
        ] {
            let helper = format!("{helpers}\nproc t {params} {{{body}}}");
            assert!(absent(&helper, call).is_empty(), "{body} for {call}");
        }
    }

    /// #3820; tclsh 8.6 decides for each whether the read fails.
    #[test]
    fn a_passed_script_reads_the_variables_of_the_procedure() {
        for (source, unset) in [
            (
                "proc t s {set y 1; eval $s}\nproc p {} {t {puts $y}}\np",
                false,
            ),
            ("proc t {y s} {eval $s}\nt 1 {puts $y}", false),
            ("proc t {y s} {catch $s}\nt 1 {if {$y} {puts ${y}}}", false),
            ("proc t s {foreach y {1 2} {eval $s}}\nt {puts $y}", false),
            (
                "proc t s {foreach i {1 2} {if {$i > 1} {eval $s}; set y 1}}\nt {puts $y}",
                false,
            ),
            (
                "proc t s {upvar #0 z y; eval $s}\nset z 1\nt {puts $y}",
                false,
            ),
            (
                "set y 1\nproc t s {global y; eval $s}\nproc p {} {t {puts $y}}\np",
                false,
            ),
            (
                "proc own s {set y 1; eval $s}\nproc t s {eval $s}\nt {own {puts $y}}",
                false,
            ),
            ("proc t s {eval $s}\nt {puts $y}", true),
            (
                "proc own s {eval $s}\nproc t s {set y 1; eval $s}\nt {own {puts $y}}",
                true,
            ),
            (
                "proc t s {upvar 1 y y; eval $s}\nproc p {} {t {puts $y}}\np",
                true,
            ),
            (
                "proc t s {variable y; eval $s}\nproc p {} {t {puts $y}}\np",
                true,
            ),
            (
                "proc t s {global y; eval $s}\nproc p {} {t {puts $y}}\np",
                true,
            ),
            (
                "set y 1\nproc t s {variable y; eval $s}\nproc p {} {t {puts $y}}\np",
                false,
            ),
            (
                "proc t s {variable y 1; eval $s}\nproc p {} {t {puts $y}}\np",
                false,
            ),
            ("proc t s {eval $s; set y 1}\nt {puts $y}", true),
            ("proc t s {global y; eval $s}\nt {puts $y}", true),
            ("proc t s {unset -nocomplain y; eval $s}\nt {puts $y}", true),
            ("proc t {l s} {puts \"y $l\"; eval $s}\nt a {puts $y}", true),
            ("proc t {y s} {eval $s}\nt $y {puts $y}", true),
        ] {
            let result = Analyser::new().analyse(source, "tcl8.6").clone();
            let items = Analyser::new().analyse_per_item(source, "tcl8.6").clone();
            assert_eq!(items, result, "per item, for:\n{source}");
            let found = (result.diagnostics.iter()).any(|found| found.code.as_str() == "W210");
            assert_eq!(found, unset, "{source}");
        }
    }

    #[test]
    fn a_parameter_that_a_passed_script_reads_is_used() {
        for (call, unused) in [("t 1 {puts $y}", false), ("t 1 {puts a}", true)] {
            let source = format!("proc t {{y s}} {{eval $s}}\n{call}\n");
            let result = Analyser::new().analyse(&source, "tcl8.6");
            let found = (result.diagnostics.iter()).any(|found| found.code.as_str() == "W214");
            assert_eq!(found, unused, "{call}");
        }
    }

    #[test]
    fn the_direction_of_a_close_is_checked_also_in_a_passed_script() {
        for (script, invalid) in [
            ("close $f sideways", true),
            ("close $f READ", true),
            ("close $f read", false),
            ("close $f w", false),
            ("close $f $side", false),
            ("close $f", false),
        ] {
            let source = format!(
                "proc t {{label script}} {{puts $label; uplevel 1 $script}}\n\
                 set f [open x w]\nset side w\nt bad {{{script}}}\n"
            );
            let result = Analyser::new().analyse(&source, "tcl8.6");
            let found = (result.diagnostics.iter()).any(|found| found.code.as_str() == "W127");
            assert_eq!(found, invalid, "{script}");
        }
    }
}
