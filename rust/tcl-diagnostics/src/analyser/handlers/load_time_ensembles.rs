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

//! What a script loaded from top to bottom does to a registry ensemble with
//! `namespace ensemble configure`, and which selectors that installs.
//!
//! The navigation tables record the written declarations. This pass follows
//! execution instead: a subcommand that an earlier statement certainly added is
//! known at a later call, and one that a later statement took away is not. A
//! statement that may not run can only take evidence away. A procedure body is
//! read with what the whole script leaves behind.

use std::collections::{HashMap, HashSet};

use super::super::state::Analyser;
use tcl_cmd_core::ensemble::{ConfigOption, SUBCOMMANDS};
use tcl_core_types::DiagCode;
use tcl_expr::ast::{BinOp, ExprNode};
use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::hooks::AnalyserHookId;
use tcl_registry::registry::ControlArmSemantics;
use tcl_registry::{ArgRole, ScriptTiming, Traits};
use tcl_source::segment::SegmentedCommand;

const MAX_DEPTH: u32 = 32;

/// Whether a command runs when the script is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Runs {
    Always,
    Perhaps,
    Never,
}

#[derive(Debug, Default)]
struct EnsembleState {
    /// The subcommands the last map write added. `None` before any write.
    added: Option<HashSet<String>>,
    /// `-subcommands` may leave the map's own keys unreachable.
    restricted: bool,
    /// `-parameters` may put other words before the subcommand.
    parameterised: bool,
    /// `-prefixes` may be off, so an abbreviation reaches `-unknown`.
    prefixless: bool,
}

impl EnsembleState {
    fn dispatches_by_map(&self) -> bool {
        !self.restricted && !self.parameterised
    }

    fn installs(&self, subcommand: &str) -> bool {
        self.dispatches_by_map()
            && self
                .added
                .as_ref()
                .is_some_and(|keys| keys.contains(subcommand))
    }
}

#[derive(Default)]
struct LoadWalk {
    ensembles: HashMap<String, EnsembleState>,
    installed: HashSet<Span>,
    /// Procedure bodies, whose calls see the ensembles that loading leaves.
    procedure_bodies: Vec<Span>,
    loaded: bool,
}

struct OptionValue<'a> {
    text: &'a str,
    token: Token,
    single: bool,
}

fn is_expanded(segment: &SegmentedCommand, word: usize) -> bool {
    segment
        .expand_word
        .as_ref()
        .and_then(|words| words.get(word))
        == Some(&true)
}

/// A word whose value is the text in the source.
fn literal_word(segment: &SegmentedCommand, word: usize) -> Option<&str> {
    let text = segment.texts.get(word)?;
    let token = segment.argv.get(word)?;
    let literal = match token.kind {
        TokenType::Str => true,
        TokenType::Cmd | TokenType::Var => false,
        _ => !text.contains(['$', '[', '\\']),
    };
    (literal && segment.single_token_word.get(word) == Some(&true) && !is_expanded(segment, word))
        .then_some(text.as_str())
}

fn is_empty_list(text: &str) -> bool {
    text.bytes().all(tcl_syntax::list::is_list_space)
}

impl Analyser {
    /// Withdraw W001 from each selector that the script has certainly added to
    /// its ensemble by the time the call is reached.
    pub(in super::super) fn withdraw_installed_ensemble_subcommands(&mut self) {
        let unknown = |code| code == DiagCode::W001;
        if !self.result.diagnostics.iter().any(|d| unknown(d.code)) {
            return;
        }
        let Ok(end) = u32::try_from(self.source.len()) else {
            return;
        };
        let mut walk = LoadWalk::default();
        self.walk_loaded_script(Span::new(0, end), Runs::Always, 0, &mut walk);
        walk.loaded = true;
        while let Some(body) = walk.procedure_bodies.pop() {
            self.walk_loaded_script(body, Runs::Perhaps, 0, &mut walk);
        }
        if !walk.installed.is_empty() {
            self.result
                .diagnostics
                .retain(|d| !unknown(d.code) || !walk.installed.contains(&d.span));
        }
    }

    fn walk_loaded_script(&mut self, span: Span, runs: Runs, depth: u32, walk: &mut LoadWalk) {
        if depth >= MAX_DEPTH || runs == Runs::Never {
            return;
        }
        for segment in self.direct_statements_in_span(span).unwrap_or_default() {
            self.walk_loaded_command(&segment, runs, depth, walk);
        }
    }

    fn walk_loaded_command(
        &mut self,
        segment: &SegmentedCommand,
        runs: Runs,
        depth: u32,
        walk: &mut LoadWalk,
    ) {
        for token in &segment.all_tokens {
            if token.kind == TokenType::Cmd {
                self.walk_substitution(token.span, runs, depth, walk);
            }
        }
        if segment.texts.is_empty() || segment.is_partial {
            return;
        }
        self.walk_expression_arguments(segment, runs, depth, walk);
        if let Some(subcommand) = literal_word(segment, 1)
            && let Some(ensemble) = self.registry_command_at(segment)
            && walk
                .ensembles
                .get(&ensemble)
                .is_some_and(|state| state.installs(subcommand))
        {
            walk.installed.insert(segment.argv[1].span);
        }
        let hook = self.resolve_analyser_hook(segment.name(), segment.args());
        match hook {
            Some(AnalyserHookId::NamespaceEnsemble) if walk.loaded => {}
            Some(AnalyserHookId::NamespaceEnsemble) => {
                self.apply_ensemble_configuration(segment, runs, walk);
            }
            // The child interpreter has ensembles of its own.
            Some(AnalyserHookId::InterpEval) => {}
            _ => self.walk_loaded_bodies(segment, runs, depth, walk),
        }
    }

    /// `span` is a command token's: from its `[` up to its `]`.
    fn walk_substitution(&mut self, span: Span, runs: Runs, depth: u32, walk: &mut LoadWalk) {
        if span.len() > 1 {
            let script = Span::new(span.start() + 1, span.end());
            self.walk_loaded_script(script, runs, depth + 1, walk);
        }
    }

    fn walk_loaded_bodies(
        &mut self,
        segment: &SegmentedCommand,
        runs: Runs,
        depth: u32,
        walk: &mut LoadWalk,
    ) {
        let context = self.analysis_context();
        let args: Vec<&str> = segment.args().iter().map(String::as_str).collect();
        let query = context.context().authoring_query();
        let facts = context.commands().facts();
        if facts
            .invocation_traits(segment.name(), &args, Some(query))
            .contains(Traits::BODY_RUNS_IN_OWN_FRAME)
        {
            let arms = self.control_arms_for_segment(segment).arms;
            walk.procedure_bodies
                .extend(arms.iter().map(|arm| arm.body_span));
            return;
        }
        let computed = segment
            .args()
            .iter()
            .enumerate()
            .any(|(index, _)| literal_word(segment, index + 1).is_none());
        let env = HashMap::new();
        for arm in self.control_arms_for_segment(segment).arms {
            let timing = segment
                .arg_tokens()
                .iter()
                .position(|token| token.span == arm.body_span)
                .or_else(|| self.control_arm_body_index(&arm))
                .and_then(|index| facts.script_timing(segment.name(), &args, index, Some(query)));
            let selected = match (timing, self.control_arm_semantics_for(&arm)) {
                (Some(ScriptTiming::ReferenceOnly), _) => Runs::Never,
                (Some(ScriptTiming::Deferred), _) => Runs::Perhaps,
                (Some(ScriptTiming::SameInvocation), Some(ControlArmSemantics::FrameBoundary)) => {
                    Runs::Always
                }
                (
                    _,
                    Some(ControlArmSemantics::Always | ControlArmSemantics::CompletionBoundary),
                ) => Runs::Always,
                (_, Some(ControlArmSemantics::Selected)) => {
                    match self.control_body_is_selected("", &arm, &env, depth) {
                        Some(true) => Runs::Always,
                        Some(false) => Runs::Never,
                        None => Runs::Perhaps,
                    }
                }
                (None, None) if computed => Runs::Perhaps,
                (_, None) if !computed => Runs::Always,
                _ => Runs::Perhaps,
            };
            self.walk_loaded_script(arm.body_span, runs.max(selected), depth + 1, walk);
        }
    }

    /// The substitutions in a braced expression run as the operators reach
    /// them, so `0 && [cmd]` never runs `cmd`.
    fn walk_expression_arguments(
        &mut self,
        segment: &SegmentedCommand,
        runs: Runs,
        depth: u32,
        walk: &mut LoadWalk,
    ) {
        let context = self.analysis_context();
        let args: Vec<&str> = segment.args().iter().map(String::as_str).collect();
        let facts = context.commands().facts();
        let mut indices = facts.arg_indices_for_role(segment.name(), &args, ArgRole::Expr);
        indices.sort_unstable();
        for (order, index) in indices.into_iter().enumerate() {
            let Some(token) = segment.arg_tokens().get(index) else {
                continue;
            };
            let text = args[index];
            if token.kind != TokenType::Str || !text.contains('[') {
                continue;
            }
            let runs = if order == 0 {
                runs
            } else {
                runs.max(Runs::Perhaps)
            };
            let parsed = tcl_expr::expr::parser::parse_expr_for_profile(text, Some(self.profile));
            let policy = tcl_values::expr::FoldPolicy::from_registry(facts);
            let mut commands = Vec::new();
            reached_commands(&parsed, policy, runs, 0, &mut commands);
            let base = token.span.start() + u32::from(token.content_offset);
            for (start, end, runs) in commands {
                self.walk_substitution(Span::new(base + start, base + end - 1), runs, depth, walk);
            }
        }
    }

    /// The registry command a written head names, when no rename, alias or
    /// declaration has given that name to something else.
    fn registry_command_at(&self, segment: &SegmentedCommand) -> Option<String> {
        literal_word(segment, 0)?;
        self.registry_name_at(segment.name(), segment.argv.first()?.span.start())
    }

    fn registry_name_at(&self, name: &str, at: u32) -> Option<String> {
        let namespace =
            super::super::scope::command_resolution_namespace_at(&self.result.global_scope, at);
        let local = super::qualify(&namespace, name);
        if self.command_name_disturbed(name)
            || (local != super::qualify("::", name)
                && (self.ensemble_namespaces.contains(&local)
                    || self.command_name_disturbed(&local)))
        {
            return None;
        }
        let context = self.analysis_context();
        context
            .context()
            .resolve_spec(context.commands().facts(), name)
            .map(|spec| tcl_syntax::naming::without_leading_colons(spec.name).to_owned())
    }

    fn apply_ensemble_configuration(
        &self,
        segment: &SegmentedCommand,
        runs: Runs,
        walk: &mut LoadWalk,
    ) {
        // `namespace ensemble configure NAME ?-option value ...?`
        let configures = literal_word(segment, 2)
            .and_then(|word| SUBCOMMANDS.index_of_cmd(word.as_bytes()).ok())
            .and_then(|index| SUBCOMMANDS.names().get(index))
            // registry-axis-ok: subcommands — namespace ensemble configure, already resolved by the shared subcommand table; until that table names its rows
            .is_some_and(|name| *name == "configure");
        let Some(name) = literal_word(segment, 3).filter(|_| configures) else {
            return;
        };
        let Some(ensemble) = self.registry_name_at(name, segment.argv[3].span.start()) else {
            return;
        };

        let mut words = Vec::new();
        for (index, (text, token)) in segment.texts.iter().zip(&segment.argv).enumerate().skip(4) {
            if is_expanded(segment, index) {
                if is_empty_list(text) {
                    continue;
                }
                forget(walk, ensemble);
                return;
            }
            words.push((
                literal_word(segment, index),
                OptionValue {
                    text,
                    token: *token,
                    single: segment.single_token_word.get(index) == Some(&true),
                },
            ));
        }
        let (pairs, []) = words.as_chunks::<2>() else {
            return;
        };
        let mut settings = Vec::with_capacity(pairs.len());
        for [(option, _), (_, value)] in pairs {
            let Some(option) = option else {
                forget(walk, ensemble);
                return;
            };
            match ConfigOption::resolve(option.as_bytes()) {
                Ok(option) if option.shared().is_some() => settings.push((option, value)),
                _ => return,
            }
        }

        // Tcl evaluates the values under the old configuration, and the last
        // of several `-map` options wins.
        let map = settings
            .iter()
            .rev()
            .find(|(option, _)| *option == ConfigOption::Map)
            .map(|(_, value)| {
                (runs == Runs::Always && value.single)
                    .then(|| self.added_map_keys(value.token, walk))
                    .flatten()
                    .unwrap_or_default()
            });
        let state = walk.ensembles.entry(ensemble).or_default();
        if map.is_some() {
            state.added = map;
        }
        for (option, value) in settings {
            let clears = runs == Runs::Always && value.single && is_empty_list(value.text);
            match option {
                ConfigOption::Subcommands => state.restricted = !clears,
                ConfigOption::Parameters => state.parameterised = !clears,
                ConfigOption::Prefixes => {
                    let enables = value.single
                        && tcl_registry::abbrev::resolve_boolean(value.text) == Some(true);
                    if !enables || runs == Runs::Always {
                        state.prefixless = !enables;
                    }
                }
                _ => {}
            }
        }
    }

    /// The keys that `[dict replace EXISTING key target ...]` certainly holds,
    /// whatever `EXISTING` is.
    fn added_map_keys(&self, value: Token, walk: &LoadWalk) -> Option<HashSet<String>> {
        if value.kind != TokenType::Cmd || value.span.is_empty() {
            return None;
        }
        let script = Span::new(value.span.start() + 1, value.span.end());
        let mut commands = self.direct_statements_in_span(script)?;
        let segment = commands.pop().filter(|_| commands.is_empty())?;
        let expanded = (0..segment.argv.len()).any(|word| is_expanded(&segment, word));
        if segment.is_partial || expanded {
            return None;
        }
        let command = self.registry_command_at(&segment)?;
        let mut args: Vec<&str> = segment.args().iter().map(String::as_str).collect();
        let context = self.analysis_context();
        let query = context.context().authoring_query();
        let resolved =
            context
                .commands()
                .facts()
                .resolve_invocation(segment.name(), &args, Some(query))?;
        if let Some(subcommand) = resolved.subcommand.resolved() {
            args[0] = subcommand.canonical_name;
        }
        let call = tcl_registry::model::resolve_call_in_context(
            context.commands(),
            Some(context.context()),
            segment.name(),
            &args,
        )?;
        let pairs = call.replaced_dictionary_pairs(args.len())?;
        if let Some(subcommand) = call.sub {
            // The ensemble has to reach its own implementation first.
            let backing = super::qualify(call.spec.implementation_namespace?, subcommand.name);
            let at = segment.argv.first()?.span.start();
            if self.registry_name_at(&backing, at).is_none() {
                return None;
            }
            let written = literal_word(&segment, 1)?;
            if walk.ensembles.get(&command).is_some_and(|state| {
                state.added.is_some()
                    || !state.dispatches_by_map()
                    || (state.prefixless && written != subcommand.name)
            }) {
                return None;
            }
        }
        let rules = self.word_rules();
        (pairs..args.len())
            .step_by(2)
            .map(|index| {
                let key = literal_word(&segment, index + 1)?;
                let target = literal_word(&segment, index + 2)?;
                rules
                    .split_list(target)
                    .is_ok_and(|words| !words.is_empty())
                    .then(|| key.to_owned())
            })
            .collect()
    }
}

/// An option word that cannot be read may set anything.
fn forget(walk: &mut LoadWalk, ensemble: String) {
    let state = walk.ensembles.entry(ensemble).or_default();
    state.added = Some(HashSet::new());
    state.restricted = true;
    state.parameterised = true;
}

fn reached_commands(
    node: &ExprNode,
    policy: tcl_values::expr::FoldPolicy,
    runs: Runs,
    depth: u32,
    out: &mut Vec<(u32, u32, Runs)>,
) {
    if depth >= MAX_DEPTH || runs == Runs::Never {
        return;
    }
    let truth = |node| {
        tcl_values::expr::evaluate_expr_with_constants(node, &tcl_values::expr::Env::new(), policy)
            .map(|value| value != 0)
    };
    let unless = |skipped: Option<bool>| match skipped {
        Some(true) => Runs::Never,
        Some(false) => runs,
        None => runs.max(Runs::Perhaps),
    };
    match node {
        ExprNode::Command { start, end, .. } => out.push((*start, *end, runs)),
        ExprNode::Binary { op, left, right } => {
            reached_commands(left, policy, runs, depth + 1, out);
            let right_runs = match op {
                BinOp::And | BinOp::WordAnd => unless(truth(left).map(|value| !value)),
                BinOp::Or | BinOp::WordOr => unless(truth(left)),
                _ => runs,
            };
            reached_commands(right, policy, right_runs, depth + 1, out);
        }
        ExprNode::Unary { operand, .. } => reached_commands(operand, policy, runs, depth + 1, out),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            reached_commands(condition, policy, runs, depth + 1, out);
            let value = truth(condition);
            let taken = unless(value.map(|value| !value));
            reached_commands(true_branch, policy, taken, depth + 1, out);
            reached_commands(false_branch, policy, unless(value), depth + 1, out);
        }
        ExprNode::Call { args, .. } => {
            for arg in args {
                reached_commands(arg, policy, runs, depth + 1, out);
            }
        }
        _ => {}
    }
}
