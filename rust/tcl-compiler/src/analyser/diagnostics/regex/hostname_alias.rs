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

//! Flow-proven same-event hostname aliases for W316.
//!
//! This recognises exact getter substitutions, case folding and scalar copies
//! in assignments, plus SSA phis whose executable inputs have host provenance.
//! Consumers are branch expressions and regexp invocations.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use tcl_cmd_core::regex::RegexFlags;
use tcl_dialect::TclVersion;
use tcl_lexer::{SourceMap, Token};
use tcl_registry::{
    ArgRole, InvocationWord, InvocationWords, ResolvedInvocation, hooks::ReturnTypeHookId,
    patterns::PatternType,
};
use tcl_syntax::expr::ast::{BinOp, ExprNode};

use crate::analyser::Analyser;
use crate::cfg::{BlockId, Terminator};
use crate::command_binding::ModuleCommandMutations;
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::ir::{CommandTokens, Statement, WordExpr, WordPart};
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use crate::ssa::{ConditionStart, SsaBlock, Symbol, Version};
use crate::value_transfer::recorded_word_value;

use super::{HostSubject, HostValue};

#[derive(Clone, Copy)]
enum Origin {
    Host(HostValue),
    Copy(Symbol, Version),
    Unknown,
}

type Key = (Symbol, Version);
type PhiInputs = HashMap<Key, (BlockId, Vec<(BlockId, Version)>)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RegexpSite {
    Statement,
    Condition,
}

struct ScalarRegexp {
    name: String,
    pattern: String,
    token: Token,
    flags: RegexFlags,
    capture_writes: Vec<String>,
}

const MAX_ALIAS_TRACE_DEPTH: usize = 128;
const MAX_ALIAS_TRACE_STEPS: usize = 8192;

struct HostFlow<'a> {
    function: &'a FunctionUnit,
    origins: &'a HashMap<Key, Origin>,
    phis: &'a PhiInputs,
    escaping: Option<&'a HashSet<String>>,
    remaining: usize,
    visiting: HashSet<Key>,
    proven_cache: HashMap<Key, HostValue>,
}

impl HostFlow<'_> {
    fn resolve(&mut self, key: Key, depth: usize) -> Option<HostValue> {
        if depth > MAX_ALIAS_TRACE_DEPTH || self.remaining == 0 {
            return None;
        }
        if let Some(&value) = self.proven_cache.get(&key) {
            return Some(value);
        }
        if let Some(escaping) = self.escaping {
            let name = self.function.ssa.var_name(key.0);
            if name.contains("::") || escaping.contains(name) {
                return None;
            }
        }
        self.remaining -= 1;
        if !self.visiting.insert(key) {
            return None;
        }
        let proven = match self.origins.get(&key).copied() {
            Some(Origin::Host(value)) => Some(value),
            Some(Origin::Copy(symbol, version)) => self.resolve((symbol, version), depth + 1),
            Some(Origin::Unknown) | None => self.resolve_phi(key, depth),
        };
        self.visiting.remove(&key);
        if let Some(value) = proven {
            self.proven_cache.insert(key, value);
        }
        proven
    }

    fn resolve_phi(&mut self, key: Key, depth: usize) -> Option<HostValue> {
        let (phi_block, all_incoming) = self.phis.get(&key)?;
        let incoming: Vec<_> = all_incoming
            .iter()
            .filter(|(pred, _)| {
                self.function
                    .sccp
                    .executable_edges
                    .contains(&(*pred, *phi_block))
            })
            .map(|&(_, version)| version)
            .collect();
        if incoming.is_empty() {
            return None;
        }
        let mut value = HostValue::Authority;
        for version in incoming {
            if self.remaining == 0 {
                return None;
            }
            self.remaining -= 1;
            if self.resolve((key.0, version), depth + 1)? == HostValue::Host {
                value = HostValue::Host;
            }
        }
        Some(value)
    }
}

pub(super) fn emit(analyser: &mut Analyser, cu: &CompilationUnit) {
    if !analyser.profile.is_irules() {
        return;
    }
    let version = TclVersion::V8_4;
    let flags = RegexFlags::for_release(version);
    let functions: Vec<_> = cu
        .procedures
        .values()
        .filter(|function| function.name.starts_with("::when::"))
        .collect();
    for function in functions {
        if !function.complexity_guarded {
            emit_function(analyser, function, cu, version, flags);
        }
    }
}

fn emit_function(
    analyser: &mut Analyser,
    function: &FunctionUnit,
    cu: &CompilationUnit,
    version: TclVersion,
    flags: RegexFlags,
) {
    let (origins, phis) = collect_origins(analyser, function, &cu.command_mutations);
    let direct = analyser.registry.as_ref().and_then(|registry| {
        (origins
            .values()
            .any(|origin| matches!(origin, Origin::Host(_)))
            && !function.dynamic_barrier_blocks_value_motion()
            && !cu.ir_module.has_dynamic_variable_trace)
            .then(|| {
                let mut escaping =
                    crate::optimiser::store_observers::ObservedNames::of(function, registry)
                        .reached();
                escaping.extend(cu.ir_module.traced_variables.iter().cloned());
                escaping
            })
    });
    for (&block_id, block) in &function.cfg.blocks {
        if !function.sccp.executable_blocks.contains(&block_id) {
            continue;
        }
        let Some(ssa_block) = function.ssa.blocks.get(&block_id) else {
            continue;
        };
        let mut direct_flow = direct.as_ref().map(|escaping| HostFlow {
            function,
            origins: &origins,
            phis: &phis,
            escaping: Some(escaping),
            remaining: MAX_ALIAS_TRACE_STEPS,
            visiting: HashSet::new(),
            proven_cache: HashMap::new(),
        });
        if let Some(flow) = &mut direct_flow {
            emit_direct_commands(analyser, cu, ssa_block, flow, version);
        }
        let Some(Terminator::Branch {
            condition: original_condition,
            condition_base: Some(base),
            span,
            ..
        }) = &block.terminator
        else {
            continue;
        };
        let Some(condition) = condition_in_source(original_condition, &cu.source, *base) else {
            continue;
        };
        if contains_command_substitution(&condition) {
            if let Some(flow) = &mut direct_flow {
                emit_condition_regexps(
                    analyser,
                    cu,
                    ConditionSite {
                        expression: &condition,
                        span: *span,
                        base: *base,
                    },
                    ssa_block,
                    flow,
                    version,
                );
            }
            continue;
        }
        let mut matches = Vec::new();
        collect_matches(&condition, &mut matches);
        for (name, pattern, start) in matches {
            if name.contains('(') {
                continue;
            }
            let Some(symbol) = function.ssa.var_symbol(&name) else {
                continue;
            };
            let Some(&reaching) = ssa_block.exit_versions.get(&symbol) else {
                continue;
            };
            let mut flow = HostFlow {
                function,
                origins: &origins,
                phis: &phis,
                escaping: None,
                remaining: MAX_ALIAS_TRACE_STEPS,
                visiting: HashSet::new(),
                proven_cache: HashMap::new(),
            };
            let key = (symbol, reaching);
            let Some(mut subject) = flow.resolve(key, 0) else {
                continue;
            };
            // The existing hostname hints allow observable scalars. Keep the
            // stronger authority proof subject to the same guards as regexp.
            if subject == HostValue::Authority
                && direct_flow.as_mut().and_then(|flow| flow.resolve(key, 0)) != Some(subject)
            {
                subject = HostValue::Host;
            }
            emit_pattern(analyser, *base, start, &pattern, subject, version, flags);
        }
    }
}

// Reparse an iRules-only expression only when its recorded base selects
// the exact expression text in the original source.
fn condition_in_source<'a>(
    condition: &'a ExprNode,
    source: &str,
    base: u32,
) -> Option<Cow<'a, ExprNode>> {
    let ExprNode::Raw { text } = condition else {
        return Some(Cow::Borrowed(condition));
    };
    let start = base as usize;
    let end = start.checked_add(text.len())?;
    if source.get(start..end) != Some(text.as_str()) {
        return None;
    }
    let parsed = crate::expr_parser::parse_expr(text, Some("f5-irules"));
    (!matches!(parsed, ExprNode::Raw { .. })).then_some(Cow::Owned(parsed))
}

fn condition_regexp(
    analyser: &Analyser,
    cu: &CompilationUnit,
    condition: &ExprNode,
    base: u32,
    version: TclVersion,
) -> Option<ScalarRegexp> {
    let node = match condition {
        ExprNode::Unary { op, operand } if op.yields_boolean() => operand.as_ref(),
        _ => condition,
    };
    let (call, tokens) = condition_command(node, &cu.source, base, analyser.lexer_config())?;
    scalar_regexp(
        analyser,
        &call,
        tokens.words(),
        &cu.command_mutations,
        version,
        RegexpSite::Condition,
    )
}

fn condition_command(
    node: &ExprNode,
    source: &str,
    base: u32,
    config: tcl_lexer::LexerConfig,
) -> Option<(SegmentedCommand, CommandTokens)> {
    let ExprNode::Command { text, start, .. } = node else {
        return None;
    };
    let start = base.checked_add(*start)?;
    let end = (start as usize).checked_add(text.len())?;
    let written = source.get(start as usize..end)?;
    if written != text {
        return None;
    }
    let inner = written.strip_prefix('[')?.strip_suffix(']')?;
    let inner_base = start.checked_add(1)?;
    let [call]: [SegmentedCommand; 1] =
        segment_commands_with_offset_and_config(inner, inner_base, config)
            .try_into()
            .ok()?;
    let map = SourceMap::new(inner).with_base(inner_base, 0, 0);
    let tokens = CommandTokens::from_segmented(&map, config, &call);
    Some((call, tokens))
}

#[derive(Clone, Copy)]
struct ConditionSite<'a> {
    expression: &'a ExprNode,
    span: Option<tcl_lexer::Span>,
    base: u32,
}

fn emit_condition_regexps(
    analyser: &mut Analyser,
    cu: &CompilationUnit,
    site: ConditionSite<'_>,
    block: &SsaBlock,
    flow: &mut HostFlow<'_>,
    version: TclVersion,
) {
    let braced = site.span.is_some_and(|span| {
        span.start().checked_add(1) == Some(site.base)
            && cu.source.as_bytes().get(span.start() as usize) == Some(&b'{')
    });
    let Some(reads) = condition_regexps(
        analyser,
        cu,
        site.expression,
        site.base,
        version,
        braced,
        flow,
    ) else {
        return;
    };
    let entry_versions = site
        .span
        .filter(|_| !reads.assigned.is_empty())
        .and_then(|span| condition_entry_uses(flow.function, block, span, &reads.assigned));
    for regexp in reads.regexps {
        let versions = if reads.assigned.contains(&regexp.name) {
            entry_versions
        } else {
            Some(&block.exit_versions)
        };
        if let Some(versions) = versions {
            emit_scalar_regexp(analyser, flow, versions, &regexp, version);
        }
    }
}

#[derive(Default)]
struct ConditionRegexps {
    regexps: Vec<ScalarRegexp>,
    assigned: HashSet<String>,
}

#[derive(Default)]
struct ConditionWrites {
    reaching: HashSet<String>,
    ternaries: Vec<TernaryWrites>,
}

struct TernaryWrites {
    incoming: HashSet<String>,
    true_arm: Option<HashSet<String>>,
}

impl ConditionWrites {
    fn operand<'a>(&mut self, step: crate::var_refs::ExpressionStep<'a>) -> Option<&'a ExprNode> {
        use crate::var_refs::ExpressionStep;

        match step {
            ExpressionStep::Operand { node, .. } => return Some(node),
            ExpressionStep::MathCall { .. }
            | ExpressionStep::Rhs { .. }
            | ExpressionStep::ShortCircuit { .. } => {}
            ExpressionStep::Fork { .. } => self.ternaries.push(TernaryWrites {
                incoming: self.reaching.clone(),
                true_arm: None,
            }),
            ExpressionStep::Alternate { completes } => {
                let branch = self.ternaries.last_mut().expect("forked ternary");
                let wrote = std::mem::replace(&mut self.reaching, branch.incoming.clone());
                branch.true_arm = completes.then_some(wrote);
            }
            ExpressionStep::Merge { completes } => {
                let branch = self.ternaries.pop().expect("forked ternary");
                if completes {
                    self.reaching.extend(branch.true_arm.into_iter().flatten());
                } else {
                    // Both arms can fail inside a short-circuited operand.
                    // The path that bypasses it still has the incoming writes.
                    self.reaching = branch.true_arm.unwrap_or(branch.incoming);
                }
            }
        }
        None
    }
}

fn condition_regexps(
    analyser: &Analyser,
    cu: &CompilationUnit,
    condition: &ExprNode,
    base: u32,
    version: TclVersion,
    braced: bool,
    flow: &HostFlow<'_>,
) -> Option<ConditionRegexps> {
    if let Some(regexp) = condition_regexp(analyser, cu, condition, base, version)
        && regexp.capture_writes.is_empty()
    {
        return Some(ConditionRegexps {
            regexps: vec![regexp],
            ..ConditionRegexps::default()
        });
    }
    if !braced
        || !cu.ir_module.traced_variables.is_empty()
        || !crate::var_refs::condition_has_builtin_operators(condition, 0)
    {
        return None;
    }
    let registry = analyser.registry.as_deref()?;
    let mut safe = true;
    let mut reads = ConditionRegexps::default();
    let escaping = flow.escaping?;
    let mut writes = ConditionWrites::default();
    let collect_path_step = &mut |step| {
        let Some(operand) = writes.operand(step) else {
            return false;
        };
        match operand {
            ExprNode::Command { .. } => {
                if let Some(regexp) = condition_regexp(analyser, cu, operand, base, version) {
                    if regexp
                        .capture_writes
                        .iter()
                        .any(|name| escaping.contains(name))
                    {
                        safe = false;
                        return false;
                    }
                    // Regexp reads its subject before writing match variables.
                    let before_write = !writes.reaching.contains(&regexp.name);
                    writes
                        .reaching
                        .extend(regexp.capture_writes.iter().cloned());
                    reads.assigned.extend(regexp.capture_writes.iter().cloned());
                    if before_write {
                        reads.regexps.push(regexp);
                    }
                } else if let Some(target) =
                    literal_condition_assignment(analyser, cu, operand, base)
                    && !escaping.contains(&target)
                {
                    writes.reaching.insert(target.clone());
                    reads.assigned.insert(target);
                } else {
                    safe = false;
                }
            }
            ExprNode::Literal { .. } => {}
            ExprNode::Var { text, .. } => {
                let name = crate::value_provenance::pure_copy_source(text, analyser.lexer_config());
                if name.is_none_or(|name| name.contains("::") || escaping.contains(name)) {
                    safe = false;
                }
            }
            ExprNode::String { text, .. } => {
                if !text.starts_with('{')
                    && (text.contains('$') || text.contains('[') || text.contains('\\'))
                {
                    safe = false;
                }
            }
            _ => safe = false,
        }
        false
    };
    crate::var_refs::visit_expression_paths_before_error(
        condition,
        crate::tcl_expr_eval::FoldPolicy::from_registry(registry),
        collect_path_step,
    );
    safe.then_some(reads)
}

fn literal_condition_assignment(
    analyser: &Analyser,
    cu: &CompilationUnit,
    node: &ExprNode,
    base: u32,
) -> Option<String> {
    let registry = analyser.registry.as_deref()?;
    let (call, tokens) = condition_command(node, &cu.source, base, analyser.lexer_config())?;
    let head = call.name();
    if call.is_partial
        || registry.get(head)?.lowering_hook != Some(tcl_registry::hooks::LoweringHookId::Set)
        || !cu.command_mutations.trusts(head)
        || !cu.command_mutations.trusts_proc_binding(head)
        || super::super::utils::proc_shadows_call(
            &analyser.result.all_procs,
            &crate::naming::normalise_qualified_name(head),
            call.span.start(),
        )
    {
        return None;
    }
    let [
        WordExpr::Literal { .. },
        WordExpr::Literal { text: target, .. },
        value,
    ] = tokens.words()
    else {
        return None;
    };
    if !literal_local_name(target)
        || !matches!(
            value,
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
        )
    {
        return None;
    }
    Some(target.clone())
}

fn literal_local_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

// The final typed marker holds the incoming state for the matching condition.
// Its definitions must agree with the complete set of writes proven by the walk.
fn condition_entry_uses<'a>(
    function: &FunctionUnit,
    block: &'a SsaBlock,
    condition_span: tcl_lexer::Span,
    assigned: &HashSet<String>,
) -> Option<&'a HashMap<Symbol, Version>> {
    let owner = function.cfg.condition_owners.get(&condition_span)?;
    let ConditionStart::BeforeMarker(_, marker) =
        block.condition_start(condition_span, owner.command)
    else {
        return None;
    };
    if !marker.may_defs.is_empty()
        || marker.defs.len() != assigned.len()
        || !marker
            .defs
            .keys()
            .all(|symbol| assigned.contains(function.ssa.var_name(*symbol)))
    {
        return None;
    }
    Some(&marker.uses)
}

fn emit_direct_commands(
    analyser: &mut Analyser,
    cu: &CompilationUnit,
    block: &SsaBlock,
    flow: &mut HostFlow<'_>,
    version: TclVersion,
) {
    for statement in &block.statements {
        let Some(regexp) = direct_regexp(
            analyser,
            flow.function,
            &statement.statement,
            &cu.source,
            &cu.command_mutations,
            version,
        ) else {
            continue;
        };
        emit_scalar_regexp(analyser, flow, &statement.uses, &regexp, version);
    }
}

fn emit_scalar_regexp(
    analyser: &mut Analyser,
    flow: &mut HostFlow<'_>,
    versions: &HashMap<Symbol, Version>,
    regexp: &ScalarRegexp,
    version: TclVersion,
) {
    let Some(symbol) = flow.function.ssa.var_symbol(&regexp.name) else {
        return;
    };
    let Some(&reaching) = versions.get(&symbol) else {
        return;
    };
    if let Some(subject) = flow.resolve((symbol, reaching), 0)
        && let Some(source) = analyser.regex_word_source(&regexp.pattern, regexp.token)
    {
        analyser.emit_hostname_network_findings(
            &regexp.pattern,
            &source,
            subject,
            version,
            regexp.flags,
        );
    }
}

// Settle the one scalar read before consulting SSA. Another substitution in
// the invocation could mutate the frame before the read takes place.
fn single_scalar_argument<'a>(
    analyser: &Analyser,
    words: &'a [WordExpr],
    mutations: &ModuleCommandMutations,
    offset: u32,
) -> Option<(usize, &'a str)> {
    let mut subject = None;
    for (index, word) in words.iter().enumerate() {
        match word {
            WordExpr::Variable { spelling, .. } if subject.is_none() => {
                subject = Some((
                    index.checked_sub(1)?,
                    crate::value_provenance::pure_copy_source(spelling, analyser.lexer_config())?,
                ));
            }
            WordExpr::CommandSubstitution { spelling, .. } if subject.is_none() => {
                let HostSubject::Scalar(name) =
                    analyser.host_subject_origin(spelling, Some(mutations), offset)?
                else {
                    return None;
                };
                subject = Some((index.checked_sub(1)?, name));
            }
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => {}
            WordExpr::Template {
                parts,
                rejected: None,
                ..
            } if parts
                .iter()
                .all(|part| matches!(part, WordPart::Text { .. })) => {}
            _ => return None,
        }
    }
    subject
}

fn direct_regexp(
    analyser: &Analyser,
    function: &FunctionUnit,
    statement: &Statement,
    source: &str,
    mutations: &ModuleCommandMutations,
    version: TclVersion,
) -> Option<ScalarRegexp> {
    let Statement::Call {
        span,
        command,
        canonical_command,
        tokens: Some(tokens),
        ..
    } = statement
    else {
        return None;
    };
    let qualified = crate::naming::normalise_qualified_name(command);
    let span = function.abs_span(*span);
    if canonical_command
        .as_ref()
        .is_some_and(|canonical| crate::naming::normalise_qualified_name(canonical) != qualified)
        || analyser.registry.as_deref()?.get(command)?.return_type_hook
            != Some(ReturnTypeHookId::Regexp)
    {
        return None;
    }

    let commands = segment_commands_with_offset_and_config(
        source.get(span.as_range())?,
        span.start(),
        analyser.lexer_config(),
    );
    let [call] = commands.as_slice() else {
        return None;
    };
    if call.texts != tokens.argv_texts {
        return None;
    }
    scalar_regexp(
        analyser,
        call,
        tokens.words(),
        mutations,
        version,
        RegexpSite::Statement,
    )
}

fn scalar_regexp(
    analyser: &Analyser,
    call: &SegmentedCommand,
    tokens: &[WordExpr],
    mutations: &ModuleCommandMutations,
    version: TclVersion,
    site: RegexpSite,
) -> Option<ScalarRegexp> {
    let command = call.name();
    let registry = analyser.registry.as_deref()?;
    if call.is_partial
        || registry.get(command)?.return_type_hook != Some(ReturnTypeHookId::Regexp)
        || !mutations.observed_binding_is_the_builtin(command)
        || !mutations.observed_proc_binding(command)
        || super::super::utils::proc_shadows_call(
            &analyser.result.all_procs,
            &crate::naming::normalise_qualified_name(command),
            call.span.start(),
        )
    {
        return None;
    }
    let (subject, name) = single_scalar_argument(analyser, tokens, mutations, call.span.start())?;
    let arg_tokens = call.argv.get(1..)?;
    let values = analyser.literal_regex_arguments(
        call.texts.get(1..)?,
        arg_tokens,
        call.single_token_word.get(1..)?,
        &[],
    );
    let words: Vec<_> = values
        .iter()
        .map(|value| {
            value
                .as_deref()
                .map_or(InvocationWord::Dynamic, InvocationWord::Literal)
        })
        .collect();
    let resolved = tcl_registry::model::resolve_invocation_words_in_context(
        registry,
        analyser
            .context
            .as_deref()
            .map(tcl_registry::model::ContextRegistry::context),
        InvocationWords::structured(InvocationWord::Literal(command), &words),
    )?;
    let options = resolved.option_effects();
    if !options.complete
        || options.reserved_trailing_words() == Some(1)
        || subject != options.option_end.saturating_add(1)
    {
        return None;
    }
    let capture_writes = if site == RegexpSite::Condition {
        if options.suppresses(ArgRole::VarWrite) {
            return None;
        }
        literal_capture_targets(&resolved, subject + 1..arg_tokens.len())?
    } else {
        Vec::new()
    };
    let pattern = resolved
        .pattern_args()
        .into_iter()
        .find(|arg| arg.kind == PatternType::Regex)?;
    let index = usize::from(pattern.index);
    Some(ScalarRegexp {
        name: name.to_owned(),
        pattern: resolved.words.arguments().literal_at(index)?.to_owned(),
        token: *arg_tokens.get(index)?,
        flags: options.regex_flags(version),
        capture_writes,
    })
}

fn literal_capture_targets(
    invocation: &ResolvedInvocation<'_, '_>,
    tail: std::ops::Range<usize>,
) -> Option<Vec<String>> {
    if !tail.is_empty()
        && !invocation
            .arg_roles()?
            .into_iter()
            .filter_map(|(index, role)| (role == ArgRole::VarWrite).then_some(index))
            .eq(tail.clone())
    {
        return None;
    }
    let arguments = invocation.words.arguments();
    tail.map(|index| {
        let target = arguments.literal_at(index)?;
        literal_local_name(target).then(|| target.to_owned())
    })
    .collect()
}

fn collect_origins(
    analyser: &Analyser,
    function: &FunctionUnit,
    mutations: &ModuleCommandMutations,
) -> (HashMap<Key, Origin>, PhiInputs) {
    let mut origins = HashMap::new();
    let mut phis = HashMap::new();
    for (&block_id, block) in &function.cfg.blocks {
        let Some(ssa_block) = function.ssa.blocks.get(&block_id) else {
            continue;
        };
        for phi in &ssa_block.phis {
            origins.insert((phi.name, phi.version), Origin::Unknown);
            phis.insert(
                (phi.name, phi.version),
                (
                    block_id,
                    phi.incoming
                        .iter()
                        .map(|(&pred, &version)| (pred, version))
                        .collect(),
                ),
            );
        }
        for (index, statement) in block.statements.iter().enumerate() {
            let Some(ssa_statement) = ssa_block.statements.get(index) else {
                continue;
            };
            let origin = assignment_origin(analyser, function, statement, ssa_statement, mutations);
            for (&symbol, &version) in &ssa_statement.defs {
                origins.insert((symbol, version), origin.unwrap_or(Origin::Unknown));
            }
        }
    }
    (origins, phis)
}

fn assignment_origin(
    analyser: &Analyser,
    function: &FunctionUnit,
    statement: &Statement,
    ssa_statement: &crate::ssa::SsaStatement,
    mutations: &ModuleCommandMutations,
) -> Option<Origin> {
    if !mutations.observed_binding_is_the_builtin("::set") || !ssa_statement.may_defs.is_empty() {
        return None;
    }
    let (name, tokens) = match statement {
        Statement::AssignValue {
            name,
            tokens: Some(tokens),
            ..
        } => (name.as_str(), tokens),
        Statement::Call {
            command,
            canonical_command,
            args,
            tokens: Some(tokens),
            span,
            ..
        } if args.len() == 2
            && crate::naming::normalise_qualified_name(
                canonical_command.as_deref().unwrap_or(command),
            ) == "::set"
            && !super::super::utils::proc_shadows_call(
                &analyser.result.all_procs,
                "::set",
                span.start(),
            ) =>
        {
            (args[0].as_str(), tokens)
        }
        _ => return None,
    };
    if ssa_statement.defs.len() != 1
        || ssa_statement
            .defs
            .keys()
            .next()
            .is_none_or(|symbol| function.ssa.var_name(*symbol) != name)
        || name.contains('(')
    {
        return None;
    }
    let source_name = match tokens.word_exprs.get(2)? {
        WordExpr::CommandSubstitution { spelling, .. } => {
            match analyser.host_subject_origin(
                spelling,
                Some(mutations),
                function.abs_span(statement.span()).start(),
            )? {
                HostSubject::Getter(value) => return Some(Origin::Host(value)),
                HostSubject::Scalar(name) => name,
            }
        }
        WordExpr::Variable { spelling, .. } => crate::naming::element_var_name(spelling),
        _ => return None,
    };
    if source_name.contains('(') || ssa_statement.uses.len() != 1 {
        return None;
    }
    let (&source_symbol, &source_version) = ssa_statement.uses.iter().next()?;
    (function.ssa.var_name(source_symbol) == source_name)
        .then_some(Origin::Copy(source_symbol, source_version))
}

fn contains_command_substitution(node: &ExprNode) -> bool {
    match node {
        ExprNode::Command { .. } => true,
        ExprNode::String { text, .. } => {
            if !text.starts_with('"') {
                return false;
            }
            let mut escaped = false;
            for byte in text
                .as_bytes()
                .iter()
                .copied()
                .skip(1)
                .take(text.len().saturating_sub(2))
            {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'[' {
                    return true;
                }
            }
            false
        }
        ExprNode::Unary { operand, .. } => contains_command_substitution(operand),
        ExprNode::Binary { left, right, .. } => {
            contains_command_substitution(left) || contains_command_substitution(right)
        }
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
            ..
        } => {
            contains_command_substitution(condition)
                || contains_command_substitution(true_branch)
                || contains_command_substitution(false_branch)
        }
        _ => false,
    }
}

fn collect_matches(node: &ExprNode, out: &mut Vec<(String, String, u32)>) {
    match node {
        ExprNode::Binary {
            op: BinOp::MatchesRegex,
            left,
            right,
            ..
        } => {
            if let (ExprNode::Var { name, .. }, ExprNode::String { text, start, .. }) =
                (left.as_ref(), right.as_ref())
                && text.len() >= 2
                && ((text.starts_with('"') && text.ends_with('"'))
                    || (text.starts_with('{') && text.ends_with('}')))
            {
                out.push((name.clone(), text.clone(), *start));
            }
        }
        ExprNode::Binary { left, right, .. } => {
            collect_matches(left, out);
            collect_matches(right, out);
        }
        ExprNode::Unary { operand, .. } => collect_matches(operand, out),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
            ..
        } => {
            collect_matches(condition, out);
            collect_matches(true_branch, out);
            collect_matches(false_branch, out);
        }
        _ => {}
    }
}

fn emit_pattern(
    analyser: &mut Analyser,
    expression_base: u32,
    start: u32,
    source_literal: &str,
    subject: HostValue,
    version: TclVersion,
    flags: RegexFlags,
) {
    let Some(body) = source_literal.get(1..source_literal.len().saturating_sub(1)) else {
        return;
    };
    let braced = source_literal.starts_with('{');
    let config = analyser.lexer_config();
    let Some(value) = recorded_word_value(body, braced, &config) else {
        return;
    };
    // `condition_base` is an absolute source anchor and is shifted alongside
    // the function by the lattice rebase step.
    let Some(literal_start) = expression_base.checked_add(start) else {
        return;
    };
    let Some(base) = literal_start.checked_add(1) else {
        return;
    };
    let Some(source) =
        crate::regex_source::PatternSource::at(base).project(body, &value, braced, config)
    else {
        return;
    };
    analyser.emit_hostname_network_findings(&value, &source, subject, version, flags);
}
