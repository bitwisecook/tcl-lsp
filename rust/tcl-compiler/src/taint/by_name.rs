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
//! What a call leaves in the variables it names for a procedure
//! (`proc q v {upvar 1 $v x; …}`, `q a`).
//!
//! Each procedure's summary tells what it stores in the variable a parameter
//! names, and whether that variable may still hold what it did. Where nothing
//! is known, the variable keeps its taint (#3629).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustc_hash::FxHashSet;

use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};
use tcl_registry::registry::InvocationCompletion;
use tcl_registry::{CommandRegistry, StateTransitionDomain};

use super::shared::is_written_by;
use super::{TaintColour, TaintCtx, TaintLattice, Traits, ValueKey, version_before, word_taint};
use crate::cfg::{BlockId, Function as CfgFunction};
use crate::compilation_unit::FunctionUnit;
use crate::ir::Statement;
use crate::ir_helpers::{EvaluatedCommandSubstitutions, WordStep};
use crate::ssa::{SsaBlock, SsaFunction, SsaStatement, Symbol, Version, word_effects_host};

/// What a procedure leaves in one variable it is given the name of, or in one
/// element of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NamedPlace {
    /// The index of the parameter with the name.
    pub(super) param: usize,
    element: Option<String>,
    /// The taint it has whatever the caller holds.
    base: TaintLattice,
    /// What else reaches it, with the colours that lasts.
    from: Vec<(Input, TaintLattice)>,
}

impl NamedPlace {
    /// The place, tainted without a proof.
    pub(crate) fn unproven(self) -> Self {
        Self {
            base: TaintLattice::tainted(),
            ..self
        }
    }
}

/// A value the caller has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Input {
    /// The argument for a parameter.
    Argument(usize),
    /// What the variable that a parameter names held.
    Held(usize),
}

/// The local that each parameter's variable is linked to, where a procedure's
/// links are all plain.
pub(crate) struct NamedLocals(BTreeMap<usize, String>);

impl NamedLocals {
    pub(crate) fn of(params: &[String], fu: &FunctionUnit, registry: &CommandRegistry) -> Self {
        let mut linked: Vec<(String, Option<usize>)> = Vec::new();
        for id in &fu.sccp.executable_blocks {
            let statements = fu.ssa.blocks.get(id).map(|block| &block.statements);
            for stmt in statements.into_iter().flatten() {
                let pairs = alias_pairs(&stmt.statement, registry);
                let steps = crate::cell_reads::link_transitions(&stmt.statement, registry, false);
                for step in steps {
                    let transitions = step.transitions;
                    if !step.embedded && pairs.is_some() {
                        continue;
                    }
                    if transitions.widens(StateTransitionDomain::VariableCells) {
                        return Self(BTreeMap::new());
                    }
                    for alias in transitions.variable_aliases() {
                        let Some(local) = alias.local.literal() else {
                            return Self(BTreeMap::new());
                        };
                        linked.push((local.to_owned(), None));
                    }
                }
                let Some((level, pairs)) = pairs else {
                    continue;
                };
                let (pairs, rest) = pairs.as_chunks::<2>();
                if !rest.is_empty() {
                    return Self(BTreeMap::new());
                }
                for [place, local] in pairs {
                    if local.contains(['$', '[', '{', '\\']) {
                        return Self(BTreeMap::new());
                    }
                    let param = level
                        .is_caller_frame()
                        .then(|| named_param(stmt, place, params, fu, registry))
                        .flatten();
                    linked.push((local.clone(), param));
                }
            }
        }
        let is_single = |(local, param): &&(String, Option<usize>)| {
            let same = |other: &&(String, Option<usize>)| other.0 == *local || other.1 == *param;
            let var = fu.ssa.var_symbol(local);
            linked.iter().filter(same).count() == 1
                && !local.contains(['(', ':'])
                && !var.is_some_and(|var| fu.ssa.nested.shares_a_place(&fu.ssa, var))
        };
        let single = linked.iter().filter(|(_, param)| param.is_some());
        let single = single.filter(is_single);
        Self(
            single
                .filter_map(|(local, param)| Some(((*param)?, local.clone())))
                .collect(),
        )
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The names of the linked variable and its elements in the procedure.
    fn spelled<'a>(&self, param: usize, ssa: &'a SsaFunction) -> Vec<(&'a str, Option<&'a str>)> {
        let Some(local) = self.0.get(&param) else {
            return Vec::new();
        };
        let names = ssa.var_names().iter();
        names
            .filter_map(|name| {
                let rest = name.strip_prefix(local.as_str())?;
                if rest.is_empty() {
                    return Some((name.as_str(), None));
                }
                let key = rest.strip_prefix('(')?.strip_suffix(')')?;
                Some((name.as_str(), Some(key)))
            })
            .collect()
    }
}

/// What the procedure leaves in each of `locals`, given its solution for some
/// entry taints: `solve`.
pub(crate) fn named_places(
    locals: &NamedLocals,
    params: &[String],
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    solve: impl Fn(&HashMap<String, TaintLattice>) -> HashMap<ValueKey, TaintLattice>,
) -> Vec<NamedPlace> {
    if locals.is_empty() {
        return Vec::new();
    }
    let ssa = &fu.ssa;
    let any = TaintLattice {
        colours: TaintColour::all(),
    };
    let tracked = locals
        .0
        .keys()
        .flat_map(|&param| locals.spelled(param, ssa));
    let tracked: BTreeSet<Symbol> = tracked
        .filter_map(|(name, _)| ssa.var_symbol(name))
        .collect();
    let left_versions = left_versions(fu, &tracked, registry);
    let left = |name: &str, taints: &HashMap<ValueKey, TaintLattice>| {
        let var = ssa.var_symbol(name);
        let versions = var.and_then(|var| left_versions.get(&var).map(|held| (var, held)));
        let held = versions
            .into_iter()
            .flat_map(|(var, versions)| versions.iter().map(move |&version| (var, version)))
            .filter_map(|key| taints.get(&key).copied());
        held.fold(TaintLattice::clean(), TaintLattice::join)
    };
    let mut places: Vec<(NamedPlace, &str)> = Vec::new();
    // The caller's variable, not the special one it is called here (`argv`).
    let names = locals
        .0
        .keys()
        .flat_map(|&param| locals.spelled(param, ssa));
    let unseeded: HashMap<String, TaintLattice> = names
        .map(|(name, _)| (name.to_owned(), any.sanitised()))
        .collect();
    let base = solve(&unseeded);
    for &param in locals.0.keys() {
        let spelled = locals.spelled(param, ssa);
        let is_array = spelled.iter().any(|(_, element)| element.is_some());
        let mut place = |element: Option<&str>, name| {
            let base = left(name, &base);
            // An array keeps the elements the procedure does not name.
            let kept = element.is_none() && (is_array || ssa.var_symbol(name).is_none());
            let from = if kept {
                vec![(Input::Held(param), any)]
            } else {
                Vec::new()
            };
            let element = element.map(str::to_owned);
            let place = NamedPlace {
                param,
                element,
                base,
                from,
            };
            places.push((place, name));
        };
        if !spelled.iter().any(|(_, element)| element.is_none()) {
            place(None, "");
        }
        for (name, element) in spelled {
            place(element, name);
        }
    }
    let arguments = params.iter().enumerate().map(|(index, param)| {
        let seed = HashMap::from([(param.clone(), any)]);
        (Input::Argument(index), seed)
    });
    let held = locals.0.keys().map(|&param| {
        let names = locals.spelled(param, ssa).into_iter();
        let seed = names.map(|(name, _)| (name.to_owned(), any)).collect();
        (Input::Held(param), seed)
    });
    for (input, seed) in arguments.chain(held) {
        if !seed.keys().any(|name| ssa.var_symbol(name).is_some()) {
            continue;
        }
        let taints = solve(&unseeded.clone().into_iter().chain(seed).collect());
        for (place, name) in &mut places {
            let taint = left(name, &taints);
            // What the base gives alone says nothing of the input.
            if taint.is_tainted()
                && !(place.base.is_tainted() && place.base.join(taint) == place.base)
                && !place.from.iter().any(|(known, _)| *known == input)
            {
                place.from.push((input, taint));
            }
        }
    }
    places.into_iter().map(|(place, _)| place).collect()
}

type Held = BTreeMap<Symbol, BTreeSet<Version>>;

/// The versions that each of `tracked` may have where the procedure returns to
/// its caller. The SSA form has no phi for a name that nothing reads later.
fn left_versions(
    fu: &FunctionUnit,
    tracked: &BTreeSet<Symbol>,
    registry: &CommandRegistry,
) -> Held {
    let raises = |stmt: &Statement| {
        let (Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. }) =
            stmt
        else {
            return false;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let completion = registry.invocation_completion(command, &args, None);
        completion == InvocationCompletion::Terminates
    };
    let reached = &fu.sccp.executable_blocks;
    let mut left = Held::new();
    let mut entry: HashMap<BlockId, Held> = HashMap::new();
    let start = tracked.iter().map(|&var| (var, BTreeSet::from([0])));
    entry.insert(fu.cfg.entry, start.collect());
    let order = fu.cfg.reverse_postorder().into_iter().enumerate();
    let order: HashMap<BlockId, usize> = order.map(|(place, id)| (id, place)).collect();
    // The first in this order, so that a block waits for those before it.
    let mut queue = BTreeSet::from([(0, fu.cfg.entry)]);
    while let Some((_, id)) = queue.pop_first() {
        let (Some(block), Some(ssa_block)) = (fu.cfg.blocks.get(&id), fu.ssa.blocks.get(&id))
        else {
            continue;
        };
        let mut held = entry[&id].clone();
        let clobbers = fu.ssa.value_clobbers.get(&id);
        for (index, stmt) in ssa_block.statements.iter().enumerate() {
            let defs = stmt.defs.iter().filter(|(var, _)| tracked.contains(var));
            let may_keep = defs.clone().next().is_some()
                && writes_on_success(&fu.cfg, &ssa_block.statements, index, registry);
            for (&var, &version) in defs {
                let versions = held.entry(var).or_default();
                if !may_keep {
                    versions.clear();
                }
                versions.insert(version);
            }
            let fresh = clobbers.and_then(|at| at.get(&index)).into_iter().flatten();
            for (&var, &(_, version)) in fresh.filter(|(var, _)| tracked.contains(var)) {
                held.insert(var, BTreeSet::from([version]));
            }
        }
        let successors = fu.cfg.block_successors(id);
        if successors.is_empty() && !block.statements.iter().any(raises) {
            merge(&mut left, &held);
        }
        for next in successors.into_iter().filter(|next| reached.contains(next)) {
            let is_new = !entry.contains_key(&next);
            if merge(entry.entry(next).or_default(), &held) || is_new {
                queue.insert((order.get(&next).copied().unwrap_or(0), next));
            }
        }
    }
    left
}

/// Whether statement `index` runs a command that leaves the variables it names
/// as they were where it finds nothing (`regexp`).
fn writes_on_success(
    cfg: &CfgFunction,
    statements: &[SsaStatement],
    index: usize,
    registry: &CommandRegistry,
) -> bool {
    let is_conditional = |command: &str, args: &[&str]| {
        registry
            .call_traits(command, args)
            .contains(Traits::CONDITIONAL_VARIABLE_WRITE)
    };
    let embedded = |embedded: &EvaluatedCommandSubstitutions| {
        embedded.all_commands().any(|words| {
            let words: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
            words
                .split_first()
                .is_some_and(|(command, args)| is_conditional(command, args))
        })
    };
    let stmt = &statements[index].statement;
    if let Statement::Call { command, args, .. } = stmt {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        if is_conditional(command, &args) {
            return true;
        }
    }
    if stmt.synthetic_marker().is_none() {
        return false;
    }
    if let Some(steps) = cfg.script_words.get(&stmt.span()) {
        return steps.iter().filter_map(WordStep::script).any(|text| {
            let script = format!("[{text}]");
            embedded(&crate::ir_helpers::text_command_substitutions(
                &script, registry,
            ))
        });
    }
    word_effects_host(statements, index).is_some_and(|host| {
        let host = &statements[host].statement;
        embedded(&crate::ir_helpers::evaluated_command_substitutions(
            host, registry,
        ))
    })
}

/// Add `from` to `held`; whether that adds anything.
fn merge(held: &mut Held, from: &Held) -> bool {
    let mut grown = false;
    for (&var, versions) in from {
        let known = held.entry(var).or_default();
        let before = known.len();
        known.extend(versions);
        grown |= known.len() != before;
    }
    grown
}

/// The frame and the `otherVar myVar` words of a command that links variables
/// of another frame.
fn alias_pairs<'a>(
    stmt: &'a Statement,
    registry: &CommandRegistry,
) -> Option<(FrameLevel, &'a [String])> {
    let (Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. }) = stmt
    else {
        return None;
    };
    let effect = registry.get(command)?.frame_effect?;
    (effect.layout == FrameArgLayout::AliasPairs).then(|| effect.resolve_in(args, registry))
}

/// The parameter whose value, as passed, is `word` of `stmt`.
fn named_param(
    stmt: &SsaStatement,
    word: &str,
    params: &[String],
    fu: &FunctionUnit,
    registry: &CommandRegistry,
) -> Option<usize> {
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let name = tcl_lexer::whole_var_ref(word, config)
        .filter(|extent| extent.index.is_none())?
        .name_in(word);
    let version = stmt.uses.get(&fu.ssa.var_symbol(name)?);
    let param = params.iter().position(|param| param == name)?;
    // registry-axis-ok: irreducible — the variadic `args` formal is Tcl's proc grammar (`VAR_IS_ARGS` on the last formal, `tclProc.c`), no registry fact; until never
    let is_rest = name == "args" && param + 1 == params.len();
    (version.is_none_or(|&version| version == 0) && !is_rest).then_some(param)
}

/// A call to a procedure that `Site::left` follows.
struct Call {
    callee: String,
    /// The words after the command, and whether each is its own value.
    words: Vec<(String, bool)>,
    may_skip: bool,
    /// The statement is this call: what it passes reaches the parameters.
    is_statement: bool,
}

/// `word` as `callee` gets it, less text in braces that it takes as it stands.
fn value_text(ctx: TaintCtx<'_>, callee: &str, word: &str, is_braced: bool) -> String {
    let summary = ctx.taint_summaries.and_then(|all| all.get(callee));
    let is_text = is_braced && summary.is_some_and(|summary| !summary.runs_text);
    if is_text && word.contains(['$', '[']) {
        String::new()
    } else {
        word.to_owned()
    }
}

/// A statement whose words, or whose own command, call procedures.
pub(super) struct Site<'a> {
    calls: Vec<Call>,
    /// The names its commands spell for what they write.
    spelled: BTreeSet<String>,
    /// The statement whose words the calls are in.
    host: &'a SsaStatement,
    cfg: &'a CfgFunction,
    block: &'a SsaBlock,
    index: usize,
    /// The values asked for where the statement starts.
    reads: RefCell<FxHashSet<ValueKey>>,
}

impl<'a> Site<'a> {
    /// `None` where statement `index` of `block` defines nothing by such a
    /// call.
    pub(super) fn of(
        cfg: &'a CfgFunction,
        block: &'a SsaBlock,
        index: usize,
        ctx: TaintCtx<'_>,
    ) -> Option<Self> {
        let stmt = &block.statements[index];
        let (known, _) = (ctx.known_procs?, ctx.taint_summaries?);
        if stmt.defs.is_empty() || known.is_empty() {
            return None;
        }
        let caller = ctx.caller_qname.unwrap_or("::top");
        let resolve = |name: &str| known.resolve(name, caller);
        let registry = ctx.registry;
        let is_marker = stmt.statement.synthetic_marker().is_some();
        let host = word_effects_host(&block.statements, index);
        let host = host.map_or(stmt, |host| &block.statements[host]);
        let steps = cfg.script_words.get(&stmt.statement.span());
        let mut calls = Vec::new();
        let mut spelled = BTreeSet::new();
        let mut add = |embedded: &EvaluatedCommandSubstitutions, may_skip: bool| {
            let commands = embedded.all_commands();
            let written =
                crate::ir_helpers::variable_write_effects_from_commands(commands, registry);
            spelled.extend(written.names);
            let commands = embedded.all_commands_flagging_in_frame().enumerate();
            for (at, (words, in_frame)) in commands {
                let mut words = words.iter();
                let target = words.next().and_then(|head| resolve(head.literal()?));
                calls.extend(target.map(|callee| {
                    Call {
                        words: words
                            .map(|word| {
                                let text =
                                    value_text(ctx, &callee, &word.text, word.braced_literal);
                                (text, word.literal().is_some())
                            })
                            .collect(),
                        callee,
                        may_skip: may_skip || in_frame || embedded.is_in_body(at),
                        is_statement: false,
                    }
                }));
            }
        };
        if let Some(steps) = steps.filter(|_| is_marker) {
            for step in steps {
                if let WordStep::Script { text, may_skip } = step {
                    let script = format!("[{text}]");
                    add(
                        &crate::ir_helpers::text_command_substitutions(&script, registry),
                        *may_skip,
                    );
                }
            }
        } else {
            add(
                &crate::ir_helpers::evaluated_command_substitutions(&host.statement, registry),
                false,
            );
        }
        if !is_marker {
            if let Statement::Call {
                command,
                args,
                tokens,
                ..
            } = &stmt.statement
                && registry.get(command).is_none()
                && let Some(callee) = resolve(command)
            {
                let is_value = |word: &String| !word.contains(['$', '[', '\\']);
                let is_braced = |index| {
                    let tokens = tokens.as_ref();
                    tokens.is_some_and(|tokens| tokens.arg_is_braced_literal(index))
                };
                let words = args.iter().enumerate().map(|(index, word)| {
                    let text = value_text(ctx, &callee, word, is_braced(index));
                    let is_value = is_value(&text);
                    (text, is_value)
                });
                calls.push(Call {
                    words: words.collect(),
                    callee,
                    may_skip: false,
                    is_statement: true,
                });
            } else {
                let (own, _) = super::nested::own_writes(&stmt.statement, registry);
                let arrays = own.iter().filter_map(|name| name.split_once('('));
                spelled.extend(arrays.map(|(array, _)| array.to_owned()));
                spelled.extend(own);
            }
        }
        (!calls.is_empty()).then_some(Self {
            calls,
            spelled,
            host,
            cfg,
            block,
            index,
            reads: RefCell::default(),
        })
    }

    /// The values it has been asked for that the statement itself may not read.
    pub(super) fn into_reads(self) -> impl Iterator<Item = ValueKey> {
        let host = self.host.uses.iter();
        let host: Vec<ValueKey> = host.map(|(&var, &version)| (var, version)).collect();
        self.reads.into_inner().into_iter().chain(host)
    }

    /// The taint of `var` after the statement; `None` where a command there
    /// spells the name itself. `otherwise` is that of a name the calls do not
    /// place.
    pub(super) fn left(
        &self,
        var: Symbol,
        taints: &HashMap<ValueKey, TaintLattice>,
        ctx: TaintCtx<'_>,
        otherwise: impl FnOnce() -> TaintLattice,
    ) -> Option<TaintLattice> {
        let name = ctx.ssa.var_name(var);
        if self.spelled.contains(name) {
            return None;
        }
        let before = self.before(name, taints, ctx.ssa);
        let mut held = before;
        let mut is_placed = false;
        for call in &self.calls {
            let Some(left) = self.after(call, name, held, taints, ctx) else {
                continue;
            };
            is_placed = true;
            held = if call.may_skip { held.join(left) } else { left };
        }
        Some(if is_placed {
            held
        } else if self.stores_itself(var, taints, ctx) {
            before
        } else {
            before.join(otherwise())
        })
    }

    /// Whether a procedure called here writes the global or namespace variable
    /// `var` in its own body: what it returns is no part of that.
    fn stores_itself(
        &self,
        var: Symbol,
        taints: &HashMap<ValueKey, TaintLattice>,
        ctx: TaintCtx<'_>,
    ) -> bool {
        let (name, Some(summaries)) = (ctx.ssa.var_name(var), ctx.taint_summaries) else {
            return false;
        };
        let is_other = |call: &Call| {
            let passes_taint = |word: &String| {
                !call.is_statement && word_taint(word, &self.host.uses, taints, ctx).is_tainted()
            };
            (call.words.iter()).any(|(word, _)| word == name || passes_taint(word))
                || super::interproc_call_taints_global(&call.callee, name, ctx)
        };
        let stores = |call: &Call| {
            let callee = summaries.get(&call.callee);
            callee.is_some_and(|callee| is_written_by(callee, var, self.cfg, ctx))
        };
        !self.calls.iter().any(is_other) && self.calls.iter().any(stores)
    }

    /// Whether a call here is known to leave something in `var`.
    pub(super) fn places(
        &self,
        var: Symbol,
        taints: &HashMap<ValueKey, TaintLattice>,
        ctx: TaintCtx<'_>,
    ) -> bool {
        let name = ctx.ssa.var_name(var);
        let mut calls = self.calls.iter();
        !self.spelled.contains(name)
            && calls.any(|call| {
                self.after(call, name, TaintLattice::clean(), taints, ctx)
                    .is_some()
            })
    }

    /// What `name` holds after `call`, where one of its words names it.
    fn after(
        &self,
        call: &Call,
        name: &str,
        held: TaintLattice,
        taints: &HashMap<ValueKey, TaintLattice>,
        ctx: TaintCtx<'_>,
    ) -> Option<TaintLattice> {
        let summary = ctx.taint_summaries?.get(&call.callee)?;
        let element = name.split_once('(');
        let mut left = None;
        for (param, (word, is_value)) in call.words.iter().enumerate() {
            let element = match element {
                _ if !is_value => continue,
                _ if word == name => None,
                Some((array, key)) if word == array => key.strip_suffix(')'),
                _ => continue,
            };
            let place = summary
                .places
                .iter()
                .find(|place| place.param == param && place.element.as_deref() == element)?;
            let mut taint = place.base;
            for &(input, lasts) in &place.from {
                let from = match input {
                    Input::Held(from) if from == param => held,
                    Input::Held(from) => {
                        let (word, is_value) = call.words.get(from)?;
                        if !is_value {
                            return None;
                        }
                        self.before(word, taints, ctx.ssa)
                    }
                    Input::Argument(from) => match call.words.get(from) {
                        Some((word, _)) => word_taint(word, &self.host.uses, taints, ctx),
                        None => TaintLattice::clean(),
                    },
                };
                if from.is_tainted() {
                    taint = taint.join(TaintLattice {
                        colours: from.colours & lasts.colours,
                    });
                }
            }
            // One variable named twice.
            left = Some(left.map_or(taint, |left: TaintLattice| left.join(taint)));
        }
        left
    }

    /// The taint of `name` where the statement starts.
    fn before(
        &self,
        name: &str,
        taints: &HashMap<ValueKey, TaintLattice>,
        ssa: &SsaFunction,
    ) -> TaintLattice {
        let taint = |name: &str| {
            let var = ssa.var_symbol(name)?;
            let version = version_before(self.block, self.index, var);
            self.reads.borrow_mut().insert((var, version));
            Some((version, taints.get(&(var, version)).copied()))
        };
        let own = taint(name);
        // An element nothing here wrote has the taint its array came with.
        let array = name.split_once('(').and_then(|(array, _)| taint(array));
        let array = array
            .filter(|(version, _)| *version == 0 && own.is_none_or(|(version, _)| version == 0));
        let taints = [own, array].into_iter().flatten();
        taints
            .filter_map(|(_, taint)| taint)
            .fold(TaintLattice::clean(), TaintLattice::join)
    }
}
