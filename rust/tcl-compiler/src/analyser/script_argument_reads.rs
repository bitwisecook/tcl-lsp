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

use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use super::diagnostics::{spellings_of, variables_read_first};
use super::state::Analyser;
use super::types::ProcDef;
use crate::dynamic_names::names_a_dynamic_variable;
use crate::segmenter::SegmentedCommand;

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

impl Analyser {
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
