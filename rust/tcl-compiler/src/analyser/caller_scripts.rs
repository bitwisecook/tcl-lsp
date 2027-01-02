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

//! Scripts a call passes to a procedure that runs them.
//!
//! `proc t {label script} {uplevel 1 $script}` makes the second argument of
//! every call to `t` a script of the calling frame. Once the walk has recorded
//! the procedures of the document, this pass finds those parameters and walks
//! the braced arguments that reach them, in the scope of the call or, for a
//! script that runs in another frame, in a scope of its own.
//!
//! A parameter counts when the procedure runs it whole, in one frame and
//! before it returns, and nothing in the procedure writes it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::ArgRole;
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::hover::ScriptTiming;
use tcl_syntax::naming::bareword_resolution_candidates;

use super::script_argument_reads::{NamesAtRun, OwnFrameScript, ScriptArgumentReads};
use super::state::{Analyser, InterpreterExecution};
use super::types::{ProcDef, Scope, ScopeKind};
use crate::parsing::syntax::descend::descend_token;
use crate::parsing::syntax::segment::segments_from_tree;
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};

/// The nesting of scripts, expressions and substitutions the search follows.
const MAX_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(64);

/// The frame a procedure runs a script argument in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScriptFrame {
    /// Its caller's (`uplevel 1 $p`).
    Caller,
    /// Its own (`eval $p`, `catch $p`).
    Own,
    /// The global one (`uplevel #0 $p`).
    Global,
}

/// The parameters of each procedure that hold a script it runs, by position,
/// keyed by where the procedure's name is written.
type ScriptParams = HashMap<u32, HashMap<usize, ScriptRuns>>;

/// The frame a procedure runs a script argument in, and the commands that do.
struct ScriptRuns {
    frame: ScriptFrame,
    commands: Vec<Span>,
    names: Arc<NamesAtRun>,
}

/// The frame each variable of a procedure runs in as a script; `None` for one
/// with another use or several frames.
#[derive(Default)]
struct ScriptUses(HashMap<String, Option<ScriptRuns>>);

impl ScriptUses {
    fn runs(&mut self, name: String, frame: ScriptFrame, command: Span) {
        let known = self.0.entry(name).or_insert_with(|| {
            let commands = Vec::new();
            let names = Arc::default();
            Some(ScriptRuns {
                frame,
                commands,
                names,
            })
        });
        match known {
            Some(runs) if runs.frame == frame => runs.commands.push(command),
            _ => *known = None,
        }
    }

    fn other(&mut self, name: String) {
        self.0.insert(name, None);
    }
}

/// The last name segment of every word with an open brace after it on its
/// line, among them each command that may take a braced argument.
fn words_before_a_brace(source: &str) -> HashSet<&str> {
    let mut words = HashSet::new();
    let mut from = 0;
    for (at, _) in source.match_indices('\n').chain([(source.len(), "")]) {
        if source[..at].ends_with('\\') {
            continue;
        }
        let line = &source[from..at];
        from = (at + 1).min(source.len());
        if let Some(brace) = line.rfind('{') {
            words.extend(
                line[..brace]
                    .split(|c: char| c.is_whitespace() || "{}[];\"".contains(c))
                    .filter_map(|word| word.rsplit("::").next()),
            );
        }
    }
    words
}

/// A script argument and the scope it runs in, `None` for the scope of the
/// call.
struct ScriptArgument {
    text: String,
    token: Token,
    scope: Option<Scope>,
    reads: Option<ScriptArgumentReads>,
    own: Option<OwnFrameScript>,
}

impl Analyser {
    /// Walk every literal script a call passes to a parameter its procedure
    /// runs.
    pub(super) fn walk_script_arguments(&mut self) {
        let params = self.script_params();
        if params.is_empty() {
            return;
        }
        let whole = Span::new(0, u32::try_from(self.source.len()).unwrap_or(u32::MAX));
        let mut commands = Vec::new();
        self.commands_in(whole, 0, &mut commands);
        // An outer script is walked before the ones inside it, so the scopes
        // it opens exist when they are reached.
        commands.sort_by_key(|seg| seg.span.start());
        let mut next = 0;
        while next < commands.len() {
            let scripts = self.script_arguments(&commands[next], &params);
            next += 1;
            for script in scripts {
                let mut inner = Vec::new();
                self.commands_in(script.token.span, 0, &mut inner);
                commands.splice(next..next, inner);
                self.walk_script_argument(script);
            }
        }
    }

    fn walk_script_argument(&mut self, script: ScriptArgument) {
        let ScriptArgument {
            text,
            token,
            scope,
            reads,
            own,
        } = script;
        self.script_argument_reads.extend(reads);
        self.own_frame_scripts.extend(own);
        let mut path =
            super::scope::innermost_scope_path_at(&self.result.global_scope, token.span.start());
        if let Some(scope) = scope {
            let Some(parent) = super::scope::scope_at_mut(&mut self.result.global_scope, &path)
            else {
                return;
            };
            parent.children.push(scope);
            path.push(parent.children.len() - 1);
        }
        let enclosing = self.interpreter_execution;
        self.interpreter_execution = InterpreterExecution::Possible.within(enclosing);
        self.conditional_depth += 1;
        self.analyse_body(&text, token, &path);
        self.conditional_depth -= 1;
        self.interpreter_execution = enclosing;
    }

    /// The braced words of `seg` its procedure runs as scripts.
    fn script_arguments(
        &self,
        seg: &SegmentedCommand,
        params: &ScriptParams,
    ) -> Vec<ScriptArgument> {
        let at = seg.span.start();
        let Some((def, positions)) = self
            .called_procedure(seg)
            .and_then(|def| Some((def, params.get(&def.name_span.start())?)))
        else {
            return Vec::new();
        };
        let expanded = seg
            .expand_word
            .as_ref()
            .and_then(|words| words.iter().position(|&expanded| expanded));
        let mut scripts: Vec<ScriptArgument> = positions
            .iter()
            .filter(|&(&index, _)| expanded.is_none_or(|first| index + 1 < first))
            .filter_map(|(&index, runs)| {
                let token = *seg.arg_tokens().get(index)?;
                let braced = token.kind == TokenType::Str
                    && *seg.arg_single_token().get(index)?
                    && token.span.start() > at;
                if !braced {
                    return None;
                }
                let text = seg.args().get(index)?.clone();
                let (mut reads, mut own) = (None, None);
                let scope = match runs.frame {
                    ScriptFrame::Caller => None,
                    ScriptFrame::Own => {
                        own = Some(OwnFrameScript {
                            procedure: def.qualified_name.clone(),
                            span: token.span,
                            names: Arc::clone(&runs.names),
                        });
                        let found = self.reads_of_the_callers_variables(def, (&text, token));
                        reads = (!found.is_empty()).then(|| ScriptArgumentReads {
                            procedure: def.qualified_name.clone(),
                            runs: runs.commands.clone(),
                            unspelled: self.unspelled_writes_of(def, &runs.commands),
                            reads: found,
                        });
                        Some(Scope::new(ScopeKind::ProcScript, &*def.qualified_name))
                    }
                    ScriptFrame::Global => Some(Scope::new(ScopeKind::Uplevel, "#0")),
                };
                Some(ScriptArgument {
                    text,
                    token,
                    reads,
                    own,
                    scope: scope.map(|scope| Scope {
                        body_span: Some(token.span),
                        ..scope
                    }),
                })
            })
            .collect();
        scripts.sort_by_key(|script| script.token.span.start());
        scripts
    }

    /// The one procedure of this document that `seg` calls.
    pub(super) fn called_procedure(&self, seg: &SegmentedCommand) -> Option<&ProcDef> {
        let at = seg.span.start();
        let head = seg.name();
        let head_token = seg.argv.first()?;
        if head_token.kind == TokenType::Var || crate::naming::is_dynamic_word(head) {
            return None;
        }
        let namespace =
            super::scope::command_resolution_namespace_at(&self.result.global_scope, at);
        let name = bareword_resolution_candidates(&namespace, head)
            .into_iter()
            .find(|name| self.live_proc_binding(name, at))?;
        self.result.proc_def_in_effect_at(&name, at)
    }

    fn script_params(&self) -> ScriptParams {
        if self.registry.is_none() {
            return ScriptParams::new();
        }
        let heads = words_before_a_brace(&self.source);
        self.result
            .all_procs
            .values()
            .chain(self.result.superseded_procs.values().flatten())
            .filter(|def| {
                let called = def.name.rsplit("::").next().unwrap_or_default();
                !def.params_computed && heads.contains(called) && self.reads_whole_param(def)
            })
            .filter_map(|def| {
                let mut params = self.script_params_of(def);
                if self.defines_a_procedure(def) {
                    params.retain(|_, runs| runs.frame == ScriptFrame::Caller);
                }
                (!params.is_empty()).then(|| (def.name_span.start(), params))
            })
            .collect()
    }

    /// Whether `def` defines a procedure when it runs, which its script may
    /// call in place of the one the document leaves.
    fn defines_a_procedure(&self, def: &ProcDef) -> bool {
        let body = def.body_span;
        self.result
            .all_procs
            .values()
            .chain(self.result.superseded_procs.values().flatten())
            .any(|inner| (body.start()..body.end()).contains(&inner.name_span.start()))
    }

    /// Whether a word of `def`'s body may be one of its parameters alone.
    fn reads_whole_param(&self, def: &ProcDef) -> bool {
        let span = def.body_span;
        let body = self
            .source
            .get(span.start() as usize..span.end() as usize)
            .unwrap_or_default();
        body.match_indices('$').any(|(at, _)| {
            let word = body[at + 1..].trim_start_matches('{');
            def.params.iter().any(|param| {
                word.strip_prefix(param.name.as_str()).is_some_and(|rest| {
                    !rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '(' | ':'))
                })
            })
        })
    }

    /// The positions of `def`'s parameters that hold a script it runs.
    fn script_params_of(&self, def: &ProcDef) -> HashMap<usize, ScriptRuns> {
        let mut commands = Vec::new();
        self.commands_in(def.body_span, 0, &mut commands);
        let mut uses = ScriptUses::default();
        for seg in &commands {
            self.sort_script_uses(seg, &mut uses);
        }
        let fixed =
            def.params.len() - usize::from(crate::signature_scan::arity::is_variadic(&def.params));
        (0..fixed)
            .filter_map(|index| Some((index, uses.0.remove(&def.params[index].name)??)))
            .map(|(index, mut runs)| {
                if runs.frame == ScriptFrame::Own {
                    runs.names = Arc::new(self.names_at_run(def, &commands, &runs.commands));
                }
                (index, runs)
            })
            .collect()
    }

    /// Sort the variables `seg` names into those whose value it runs as a
    /// script now and those it writes, links or runs in some other way.
    fn sort_script_uses(&self, seg: &SegmentedCommand, uses: &mut ScriptUses) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let head = self
            .head_identities
            .head_words(seg.name(), seg.span.start())
            .resolved;
        let args: Vec<&str> = seg.args().iter().map(String::as_str).collect();
        let effect = registry.frame_effect(head);
        let script = effect.and_then(|effect| match effect.layout {
            FrameArgLayout::ScriptInSelectedFrame => {
                let (level, words) = effect.resolve_in(&args, registry);
                let frame = if level.is_caller_frame() {
                    Some(ScriptFrame::Caller)
                } else if level.is_global_frame() {
                    Some(ScriptFrame::Global)
                } else {
                    level.is_current_frame().then_some(ScriptFrame::Own)
                };
                Some((args.len() - words.len(), frame))
            }
            FrameArgLayout::ScriptInCurrentFrame => Some((
                effect.current_frame_script_start(&args, registry)?,
                Some(ScriptFrame::Own),
            )),
            FrameArgLayout::AliasPairs | FrameArgLayout::OpaqueCallerVars => None,
        });
        if let Some((first, frame)) = script {
            let whole = first + 1 == args.len() && seg.expand_word.is_none();
            for name in (first..args.len()).filter_map(|at| Self::simple_formal_word(seg, at)) {
                match frame.filter(|_| whole) {
                    Some(frame) => uses.runs(name, frame, seg.span),
                    None => uses.other(name),
                }
            }
            return;
        }
        if effect.is_some_and(|effect| effect.layout == FrameArgLayout::AliasPairs) {
            for &word in &args {
                uses.other(word.to_owned());
            }
        }
        for role in [ArgRole::VarWrite, ArgRole::VarCell, ArgRole::LoopVarList] {
            for index in registry.arg_indices_for_role(head, &args, role) {
                let names = args.get(index).copied().unwrap_or_default();
                for name in names.split_whitespace() {
                    uses.other(name.to_owned());
                }
            }
        }
        let bodies = registry.plain_body_arg_indices(head, &args);
        for role in ArgRole::ALL.iter().filter(|role| role.carries_script()) {
            for index in registry.arg_indices_for_role(head, &args, *role) {
                let Some(name) = Self::simple_formal_word(seg, index) else {
                    continue;
                };
                let now = *role == ArgRole::Body
                    && bodies.contains(&index)
                    && seg.expand_word.is_none()
                    && registry.script_timing(head, &args, index, None)
                        == Some(ScriptTiming::SameInvocation);
                if now {
                    uses.runs(name, ScriptFrame::Own, seg.span);
                } else {
                    uses.other(name);
                }
            }
        }
    }

    /// Every command written in the script at `span`: in its nested scripts,
    /// the substitutions of its words and those of its braced expressions.
    pub(super) fn commands_in(&self, span: Span, depth: u32, out: &mut Vec<SegmentedCommand>) {
        for seg in self.direct_statements_in_span(span).unwrap_or_default() {
            self.commands_of(seg, depth, out);
        }
    }

    fn commands_of(&self, seg: SegmentedCommand, depth: u32, out: &mut Vec<SegmentedCommand>) {
        if MAX_DEPTH.exceeded(depth) {
            return;
        }
        self.substituted_commands(&seg, depth, out);
        if let Some(registry) = self.registry.as_deref() {
            let context = self.analysis_context();
            let query = Some(context.context().authoring_query());
            let head = self
                .head_identities
                .head_words(seg.name(), seg.span.start())
                .resolved;
            let args: Vec<&str> = seg.args().iter().map(String::as_str).collect();
            let braced = |index: usize| {
                let token = *seg.arg_tokens().get(index)?;
                (token.kind == TokenType::Str && *seg.arg_single_token().get(index)?)
                    .then_some((token, args[index]))
            };
            let case = registry.case_invocation(head, &args, query);
            for index in registry.arg_indices_for_role(head, &args, ArgRole::Body) {
                let Some((token, text)) = braced(index) else {
                    continue;
                };
                match &case {
                    Some((case, call)) if call.clause_list_index == Some(index) => {
                        for (_, (_, body)) in crate::segmenter::flatten_case_list_clauses(
                            &self.source,
                            text,
                            token,
                            case,
                            self.lexer_config(),
                        ) {
                            if body.kind == TokenType::Str {
                                self.commands_in(body.span, depth + 1, out);
                            }
                        }
                    }
                    _ => self.commands_in(token.span, depth + 1, out),
                }
            }
            for index in registry.arg_indices_for_role(head, &args, ArgRole::Expr) {
                let Some((token, text)) = braced(index).filter(|(_, text)| text.contains('['))
                else {
                    continue;
                };
                // An expression is not a script: only its `[…]` groups run.
                for words in segment_commands_with_offset_and_config(
                    text,
                    token.span.start() + u32::from(token.content_offset),
                    self.lexer_config(),
                ) {
                    self.substituted_commands(&words, depth, out);
                }
            }
        }
        out.push(seg);
    }

    fn substituted_commands(
        &self,
        seg: &SegmentedCommand,
        depth: u32,
        out: &mut Vec<SegmentedCommand>,
    ) {
        let map = Self::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        for group in seg
            .all_tokens
            .iter()
            .filter(|tok| tok.kind == TokenType::Cmd)
        {
            let descended = descend_token(&map, *group, self.lexer_config());
            for inner in segments_from_tree(descended.tree(), &map) {
                self.commands_of(inner, depth + 1, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The codes reported from byte `from` on, the same from the whole
    /// document and per item.
    fn codes(source: &str, from: &str) -> Vec<String> {
        let whole = Analyser::new().analyse(source, "tcl8.6");
        let items = Analyser::new().analyse_per_item(source, "tcl8.6");
        assert_eq!(items, whole, "per item, for:\n{source}");
        let from = source.find(from).expect("the call is in the source");
        whole
            .diagnostics
            .iter()
            .filter(|found| found.span.start() as usize >= from)
            .map(|found| found.code.to_string())
            .collect()
    }

    const CALL: &str = "proc use {} {\n    t bad {nosuchcommand; string lenght abc}\n}\n";

    #[test]
    fn a_script_run_in_the_callers_frame_is_analysed_at_the_call() {
        for body in [
            "uplevel 1 $script",
            "uplevel $script",
            "puts $label; uplevel 1 $script",
            "if {[catch {uplevel 1 $script} r]} {return \"ERR $r\"} else {return $r}",
            "foreach i {1 2} {uplevel 1 $script}",
        ] {
            let helper = format!("proc t {{label script}} {{{body}}}\n");
            for source in [format!("{helper}{CALL}"), format!("{CALL}{helper}")] {
                let found = codes(&source, "proc use");
                assert!(
                    found.contains(&"W123".to_owned()) && found.contains(&"W001".to_owned()),
                    "{found:?} for:\n{source}"
                );
            }
        }
    }

    /// tclsh 8.4.20 to 9.1.0: `eval`, `catch` and a control body run the
    /// argument in the procedure's frame, `uplevel #0` in the global one.
    #[test]
    fn a_script_run_in_another_frame_is_analysed_there() {
        for body in [
            "eval $script",
            "catch $script",
            "catch $script result",
            "uplevel 0 $script",
            "uplevel #0 $script",
            "if {$label ne {}} $script",
            "foreach i {1 2} $script",
            "eval $script; catch $script",
            "return [eval $script]",
        ] {
            let source = format!("proc t {{label script}} {{{body}}}\n{CALL}");
            let found = codes(&source, "proc use");
            assert!(
                found.contains(&"W123".to_owned()) && found.contains(&"W001".to_owned()),
                "{found:?} for:\n{source}"
            );
        }
    }

    /// The commands of a script resolve in the namespace of its frame, and
    /// its variables are not those of the call.
    #[test]
    fn a_script_in_another_frame_uses_that_frames_names() {
        let source = |body: &str, call: &str| {
            format!(
                "namespace eval n {{\n    proc own {{}} {{}}\n    proc t {{script}} {{{body}}}\n}}\n\
                 proc top {{}} {{}}\n\
                 namespace eval m {{\n    proc near {{}} {{}}\n    proc use {{}} {{\n        \
                 set held 1\n        n::t {{{call}; set made 1}}\n        return $held\n    }}\n}}\n"
            )
        };
        for (body, call, known) in [
            ("eval $script", "own", true),
            ("eval $script", "top", true),
            ("eval $script", "near", false),
            ("uplevel #0 $script", "own", false),
            ("uplevel #0 $script", "top", true),
            ("uplevel #0 $script", "near", false),
            ("uplevel 1 $script", "own", false),
            ("uplevel 1 $script", "near", true),
        ] {
            let source = source(body, call);
            let found = codes(&source, "namespace eval m");
            assert_eq!(
                !found.contains(&"W123".to_owned()),
                known,
                "{found:?} for:\n{source}"
            );
            let result = Analyser::new().analyse(&source, "tcl8.6");
            let at = u32::try_from(source.find("set held").unwrap()).unwrap();
            let scope = super::super::scope::innermost_scope_at(&result.global_scope, at);
            assert!(scope.variables.contains_key("held"), "{scope:?}");
            assert_eq!(
                scope.variables.contains_key("made"),
                body == "uplevel 1 $script",
                "{body}"
            );
        }
    }

    #[test]
    fn any_other_use_of_the_script_leaves_the_argument_alone() {
        for body in [
            "uplevel 2 $script",
            "uplevel $label $script",
            "after 0 $script",
            "puts $script",
            "namespace eval n $script",
            "uplevel 1 $script; eval $script",
            "uplevel #0 $script; eval $script",
            "set script [string trim $script]; uplevel 1 $script",
            "append script x; eval $script",
            "uplevel 1 $script more",
            "eval $script more",
            "eval $label $script",
            "uplevel 1 [list puts $script]",
            "proc nosuchcommand {} {}; eval $script",
        ] {
            let source = format!("proc t {{label script}} {{{body}}}\n{CALL}");
            let found = codes(&source, "proc use");
            assert!(found.is_empty(), "{found:?} for:\n{source}");
        }
        for call in ["t {*}$words {nosuchcommand}", "t bad \"nosuchcommand $x\""] {
            let source = format!(
                "proc t {{label script}} {{uplevel 1 $script}}\nproc use {{words x}} {{{call}}}\n"
            );
            let found = codes(&source, "proc use");
            assert!(
                !found.contains(&"W123".to_owned()),
                "{found:?} for:\n{source}"
            );
        }
    }

    #[test]
    fn the_script_shares_the_variables_of_its_call() {
        let source = "proc t {script} {uplevel 1 $script}\n\
                      proc use {} {\n    set given 1\n    t {set made $given; t {nosuchcommand}}\n    return $made\n}\n";
        let result = Analyser::new().analyse(source, "tcl8.6");
        let at = u32::try_from(source.find("proc use").unwrap() + 14).unwrap();
        let scope = super::super::scope::innermost_scope_at(&result.global_scope, at);
        assert!(scope.variables.contains_key("made"), "{scope:?}");
        assert_eq!(codes(source, "proc use"), ["W123"]);
    }

    #[test]
    fn a_redefined_helper_is_read_as_the_call_reaches_it() {
        let source = "proc t {script} {uplevel 1 $script}\n\
                      t {nosuchcommand}\n\
                      proc t {script} {return $script}\n\
                      t {nosuchcommand}\n";
        let found = codes(source, "t {nosuchcommand}");
        assert_eq!(
            found.iter().filter(|code| *code == "W123").count(),
            1,
            "{found:?}"
        );
    }
}
