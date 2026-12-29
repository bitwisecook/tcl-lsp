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

//! Scripts a call passes to a procedure that runs them in the caller's frame.
//!
//! `proc t {label script} {uplevel 1 $script}` makes the second argument of
//! every call to `t` a script of the calling frame. Once the walk has recorded
//! the procedures of the document, this pass finds those parameters and walks
//! the braced arguments that reach them, in the scope of the call.
//!
//! A parameter counts when every script use of it runs it whole one frame up
//! and nothing in the procedure writes it. A script the procedure runs in its
//! own frame, in the global one or later is not walked.

use std::collections::{HashMap, HashSet};

use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::ArgRole;
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_syntax::naming::bareword_resolution_candidates;

use super::state::{Analyser, InterpreterExecution};
use super::types::ProcDef;
use crate::parsing::syntax::descend::descend_token;
use crate::parsing::syntax::segment::segments_from_tree;
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};

/// The nesting of scripts, expressions and substitutions the search follows.
const MAX_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(64);

/// The parameters of each procedure that hold a script of its caller's frame,
/// by position, keyed by where the procedure's name is written.
type ScriptParams = HashMap<u32, HashSet<usize>>;

impl Analyser {
    /// Walk every literal script a call passes to a parameter its procedure
    /// runs in the caller's frame.
    pub(super) fn walk_caller_frame_scripts(&mut self) {
        let params = self.caller_script_params();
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
            let scripts = self.caller_scripts(&commands[next], &params);
            next += 1;
            for (text, token) in scripts {
                let mut inner = Vec::new();
                self.commands_in(token.span, 0, &mut inner);
                commands.splice(next..next, inner);
                self.walk_caller_script(&text, token);
            }
        }
    }

    fn walk_caller_script(&mut self, text: &str, token: Token) {
        let path =
            super::scope::innermost_scope_path_at(&self.result.global_scope, token.span.start());
        let enclosing = self.interpreter_execution;
        self.interpreter_execution = InterpreterExecution::Possible.within(enclosing);
        self.conditional_depth += 1;
        self.analyse_body(text, token, &path);
        self.conditional_depth -= 1;
        self.interpreter_execution = enclosing;
    }

    /// The braced words of `seg` its procedure runs as scripts of this frame.
    fn caller_scripts(
        &self,
        seg: &SegmentedCommand,
        params: &ScriptParams,
    ) -> Vec<(String, Token)> {
        let at = seg.span.start();
        let Some(positions) = self
            .called_procedure(seg)
            .and_then(|def| params.get(&def.name_span.start()))
        else {
            return Vec::new();
        };
        let expanded = seg
            .expand_word
            .as_ref()
            .and_then(|words| words.iter().position(|&expanded| expanded));
        let mut scripts: Vec<(String, Token)> = positions
            .iter()
            .filter(|&&index| expanded.is_none_or(|first| index + 1 < first))
            .filter_map(|&index| {
                let token = *seg.arg_tokens().get(index)?;
                let braced = token.kind == TokenType::Str
                    && *seg.arg_single_token().get(index)?
                    && token.span.start() > at;
                braced.then(|| Some((seg.args().get(index)?.clone(), token)))?
            })
            .collect();
        scripts.sort_by_key(|(_, token)| token.span.start());
        scripts
    }

    /// The one procedure of this document that `seg` calls.
    fn called_procedure(&self, seg: &SegmentedCommand) -> Option<&ProcDef> {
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

    fn caller_script_params(&self) -> ScriptParams {
        let Some(registry) = self.registry.as_deref() else {
            return ScriptParams::new();
        };
        let runs_in_selected_frame = |name: &str| {
            registry
                .frame_effect(name)
                .is_some_and(|effect| effect.layout == FrameArgLayout::ScriptInSelectedFrame)
        };
        let sites: Vec<u32> = self
            .result
            .command_invocations
            .iter()
            .filter(|call| {
                let at = call.range.start();
                runs_in_selected_frame(self.head_identities.head_words(&call.name, at).resolved)
            })
            .map(|call| call.range.start())
            .collect();
        if sites.is_empty() {
            return ScriptParams::new();
        }
        self.result
            .all_procs
            .values()
            .chain(self.result.superseded_procs.values().flatten())
            .filter(|def| {
                let body = def.body_span;
                !def.params_computed
                    && sites
                        .iter()
                        .any(|&at| body.start() <= at && at < body.end())
            })
            .filter_map(|def| {
                let params = self.script_params_of(def);
                (!params.is_empty()).then(|| (def.name_span.start(), params))
            })
            .collect()
    }

    /// The positions of `def`'s parameters that hold a script of its caller.
    fn script_params_of(&self, def: &ProcDef) -> HashSet<usize> {
        let mut commands = Vec::new();
        self.commands_in(def.body_span, 0, &mut commands);
        let mut run_by_caller = HashSet::new();
        let mut other_use = HashSet::new();
        for seg in &commands {
            self.sort_script_uses(seg, &mut run_by_caller, &mut other_use);
        }
        let fixed =
            def.params.len() - usize::from(crate::signature_scan::arity::is_variadic(&def.params));
        (0..fixed)
            .filter(|&index| {
                let name = &def.params[index].name;
                run_by_caller.contains(name) && !other_use.contains(name)
            })
            .collect()
    }

    /// Sort the variables `seg` names into those whose value it runs one
    /// frame up and those it writes, links or runs somewhere else.
    fn sort_script_uses(
        &self,
        seg: &SegmentedCommand,
        run_by_caller: &mut HashSet<String>,
        other_use: &mut HashSet<String>,
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let head = self
            .head_identities
            .head_words(seg.name(), seg.span.start())
            .resolved;
        let args: Vec<&str> = seg.args().iter().map(String::as_str).collect();
        let effect = registry.frame_effect(head);
        if let Some(effect) = effect
            && effect.layout == FrameArgLayout::ScriptInSelectedFrame
        {
            let (level, words) = effect.resolve_in(&args, registry);
            let first = args.len() - words.len();
            let one_word = words.len() == 1 && seg.expand_word.is_none();
            for index in first..args.len() {
                if let Some(name) = Self::simple_formal_word(seg, index) {
                    if one_word && level.is_caller_frame() {
                        run_by_caller.insert(name);
                    } else {
                        other_use.insert(name);
                    }
                }
            }
            return;
        }
        if effect.is_some_and(|effect| effect.layout == FrameArgLayout::AliasPairs) {
            other_use.extend(args.iter().map(|&word| word.to_owned()));
        }
        for role in [ArgRole::VarWrite, ArgRole::VarCell, ArgRole::LoopVarList] {
            for index in registry.arg_indices_for_role(head, &args, role) {
                let names = args.get(index).copied().unwrap_or_default();
                other_use.extend(names.split_whitespace().map(str::to_owned));
            }
        }
        for role in ArgRole::ALL.iter().filter(|role| role.carries_script()) {
            for index in registry.arg_indices_for_role(head, &args, *role) {
                other_use.extend(Self::simple_formal_word(seg, index));
            }
        }
    }

    /// Every command written in the script at `span`: in its nested scripts,
    /// the substitutions of its words and those of its braced expressions.
    fn commands_in(&self, span: Span, depth: u32, out: &mut Vec<SegmentedCommand>) {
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

    /// tclsh 8.4.20 to 9.1.0: only `uplevel 1 $p` and `uplevel $p` run the
    /// argument where the call is written.
    #[test]
    fn any_other_use_of_the_script_leaves_the_argument_alone() {
        for body in [
            "eval $script",
            "uplevel #0 $script",
            "uplevel 2 $script",
            "after 0 $script",
            "puts $script",
            "uplevel 1 $script; eval $script",
            "set script [string trim $script]; uplevel 1 $script",
            "append script x; uplevel 1 $script",
            "uplevel 1 $script more",
            "uplevel 1 [list puts $script]",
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
