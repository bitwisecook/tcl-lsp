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

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use tcl_registry::frame_effect::FrameLevel;
use tcl_registry::value_transfer::{AnalysisTier, BindingKind, DomainFact, Existence, FactView};
use tcl_registry::{
    CallerFrameSelection, CommandRegistry, StateTransition, Traits, VariableAliasTarget,
};

use super::read_verdict::{ReadFrame, TraceEvidence};
use crate::cfg::{BlockId, Terminator};
use crate::compilation_unit::{ExistencePoint, FunctionUnit};
use crate::expr_ast::expr_text;
use crate::ir::{Statement, SyntheticMarker};
use crate::naming::split_element_ref;

#[derive(Default)]
pub(super) struct ReadFacts {
    names: HashSet<String>,
    reads: HashMap<String, HashMap<i32, HashMap<String, Existence>>>,
}

impl ReadFacts {
    pub(super) fn build(
        unit: &FunctionUnit,
        registry: Option<&CommandRegistry>,
        frame: &ReadFrame<'_>,
        realm: &crate::realm::CommandBindingRealm,
    ) -> Self {
        let Some(registry) = registry else {
            return Self::default();
        };
        if unit.tier != AnalysisTier::Deep
            || unit.dynamic_names.destroys
            || unit.cfg.alias_observations.names.is_empty()
        {
            return Self::default();
        }
        let prefix = |observed| Self::of_prefix(unit, registry, frame, realm, observed);
        // The reads before a link are known once the link is.
        let linked = prefix(HashSet::new());
        if linked.names.is_empty() {
            return linked;
        }
        prefix(linked.names)
    }

    /// A straight-line prefix has one sequence of links and stores. Facts after
    /// an opaque operation or where control merges are left to the ordinary
    /// reaching-definition and existence checks.
    fn of_prefix(
        unit: &FunctionUnit,
        registry: &CommandRegistry,
        frame: &ReadFrame<'_>,
        realm: &crate::realm::CommandBindingRealm,
        observed: HashSet<String>,
    ) -> Self {
        let mut cell_state = Cells::new(frame, registry);
        cell_state.observed = observed;
        let mut reads = HashMap::new();
        let mut next = Some(unit.cfg.entry);
        while let Some(id) = next {
            let Some(block) = unit.ssa.blocks.get(&id) else {
                break;
            };
            let mut of_block = HashMap::new();
            let whole = cell_state.run(block, unit, registry, realm, &mut of_block);
            reads.insert(block.name.clone(), of_block);
            next = only_next(unit, id).filter(|_| whole);
        }
        Self {
            names: cell_state.observed,
            reads,
        }
    }

    pub(super) fn tracks(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub(super) fn at(&self, block: &str, at: i32, name: &str) -> Option<Existence> {
        self.reads.get(block)?.get(&at)?.get(name).copied()
    }
}

#[derive(Clone)]
struct Cells<'a> {
    aliases: HashMap<String, String>,
    existence: HashMap<String, Existence>,
    observed: HashSet<String>,
    jim: bool,
    opaque: &'a HashSet<String>,
    /// The namespace the procedure runs in.
    namespace: String,
    /// Whether a trace may set a global again.
    may_be_traced: bool,
}

impl<'a> Cells<'a> {
    fn new(frame: &ReadFrame<'a>, registry: &CommandRegistry) -> Self {
        use tcl_dialect::model::Family;

        Self {
            aliases: HashMap::new(),
            existence: (frame.params)
                .iter()
                .map(|&name| (name.to_owned(), Existence::Bound(BindingKind::Scalar)))
                .collect(),
            observed: HashSet::new(),
            opaque: frame.extra_known_defined,
            namespace: frame.execution_namespace.to_owned(),
            may_be_traced: frame.trace_evidence == TraceEvidence::Possible,
            jim: registry
                .own_surface_query()
                .is_some_and(|query| query.core.iter().any(|(family, _)| family == Family::Jim)),
        }
    }

    fn target<'name>(&'name self, mut name: &'name str) -> Option<&'name str> {
        for _ in 0..=self.aliases.len() {
            let Some(target) = self.aliases.get(name) else {
                return Some(name);
            };
            name = target;
        }
        None
    }

    fn existence(&self, name: &str) -> Existence {
        self.target(name).map_or(Existence::MayBound, |name| {
            let fact = self.existence.get(name).copied();
            let fact = fact.unwrap_or(Existence::Unbound);
            let known = self.existence.contains_key(name) && fact != Existence::MayBound;
            // Anything may have bound a global.
            if name.starts_with("::") && !known {
                Existence::Pending
            } else {
                fact
            }
        })
    }

    fn bind(&mut self, local: &str, name: &str) -> Option<()> {
        let base = split_element_ref(name).map_or(name, |(base, _)| base);
        if self.opaque.contains(local) || self.opaque.contains(name) || self.opaque.contains(base) {
            return None;
        }
        if self.existence(local) != Existence::Unbound && !self.aliases.contains_key(local) {
            return None;
        }
        let target = if self.jim { name } else { self.target(name)? };
        if target == local {
            return None;
        }
        let target = target.to_owned();
        self.observed
            .extend([local.to_owned(), name.to_owned(), target.clone()]);
        self.aliases.insert(local.to_owned(), target);
        self.target(local).map(|_| ())
    }

    fn write(&mut self, name: &str, fact: Existence) -> Option<()> {
        let target = self.target(name)?.to_owned();
        if let Some((base, _)) = split_element_ref(&target) {
            if fact == Existence::Bound(BindingKind::Scalar) {
                if matches!(self.existence(base), Existence::Bound(BindingKind::Scalar)) {
                    return None;
                }
                self.existence
                    .insert(base.to_owned(), Existence::Bound(BindingKind::Array));
            }
        } else if fact == Existence::Unbound {
            self.existence
                .retain(|name, _| split_element_ref(name).is_none_or(|(base, _)| base != target));
            if self
                .aliases
                .values()
                .any(|name| split_element_ref(name).is_some_and(|(base, _)| base == target))
            {
                return None;
            }
        }
        if fact == Existence::Bound(BindingKind::Scalar)
            && self.existence.get(&target) == Some(&Existence::Bound(BindingKind::Array))
        {
            return None;
        }
        self.existence.insert(target, fact);
        Some(())
    }

    /// Go through `block`, recording in `reads` what each statement finds, and
    /// say whether all of it is known.
    fn run(
        &mut self,
        block: &crate::ssa::SsaBlock,
        unit: &FunctionUnit,
        registry: &CommandRegistry,
        realm: &crate::realm::CommandBindingRealm,
        reads: &mut HashMap<i32, HashMap<String, Existence>>,
    ) -> bool {
        for (index, statement) in block.statements.iter().enumerate() {
            let Ok(index) = i32::try_from(index) else {
                return false;
            };
            if matches!(
                &statement.statement,
                Statement::Call { canonical_command: None, command, span, .. }
                    if realm.binding_at(command, unit.abs_span(*span).start())
                        == crate::realm::RealmBindingFact::Rebound
            ) {
                return false;
            }
            // The effects of a host's words stand before it and name none of
            // its reads.
            let of_words = statement.statement.word_effects_host().is_some();
            let named = (statement.uses.keys().chain(statement.defs.keys()))
                .map(|&symbol| unit.ssa.var_name(symbol));
            let observed = self.observed.iter().map(String::as_str);
            for name in named.chain(observed.filter(|_| of_words)) {
                if self.observed.contains(name) {
                    let fact = self.existence(name);
                    if split_element_ref(name).is_some() && fact == Existence::Unbound {
                        continue;
                    }
                    reads
                        .entry(index)
                        .or_default()
                        .insert(name.to_owned(), fact);
                }
            }
            if !self.advance(statement, unit, registry) {
                return false;
            }
        }
        true
    }

    fn advance(
        &mut self,
        statement: &crate::ssa::SsaStatement,
        unit: &FunctionUnit,
        registry: &CommandRegistry,
    ) -> bool {
        let direct = &statement.statement;
        let nested = crate::ir_helpers::evaluated_command_substitutions(direct, registry);
        if nested.opaque || nested.all_commands().next().is_some() {
            return false;
        }
        match direct {
            Statement::AssignConst {
                name, name_braced, ..
            }
            | Statement::AssignValue {
                name, name_braced, ..
            }
            | Statement::AssignExpr {
                name, name_braced, ..
            } => self
                .write(
                    crate::naming::element_var_name_braced(name, *name_braced),
                    Existence::Bound(BindingKind::Scalar),
                )
                .is_some(),
            Statement::Call { args, .. } => {
                self.call(direct, args, statement, unit, registry).is_some()
            }
            _ => false,
        }
    }

    fn call(
        &mut self,
        statement: &Statement,
        args: &[String],
        ssa: &crate::ssa::SsaStatement,
        unit: &FunctionUnit,
        registry: &CommandRegistry,
    ) -> Option<()> {
        let head = statement.canonical_command_or_source();
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        registry.resolve_call(head, &args, registry.own_surface_query())?;
        let traits = registry.invocation_traits(head, &args, registry.own_surface_query());
        if traits.intersects(Traits::CREATES_SCOPE_ALIAS | Traits::ESTABLISHES_VARIABLE_TRACE) {
            let facts = crate::var_escape::helpers::invocation_facts(statement, registry)?;
            let transitions = facts.state_transitions.declared()?;
            if transitions.facts().is_empty() {
                return None;
            }
            for fact in transitions.facts() {
                let StateTransition::VariableCellAlias(alias) = &fact.transition else {
                    return None;
                };
                match exact_link(alias, registry) {
                    Some((local, target)) => self.bind(local, target)?,
                    None if self.may_be_traced => return None,
                    None => {
                        let (local, target) = self.global_link(alias, registry)?;
                        self.bind(local, &target)?;
                        if alias.writes_value {
                            self.write(local, Existence::Bound(BindingKind::Scalar))?;
                        }
                    }
                }
            }
        } else if traits.contains(Traits::DESTROYS_VARIABLE) {
            for index in registry.arg_indices_for_role(head, &args, tcl_registry::ArgRole::VarWrite)
            {
                self.write(args[index], Existence::Unbound)?;
            }
        } else {
            if !registry
                .arg_indices_for_role(head, &args, tcl_registry::ArgRole::Body)
                .is_empty()
            {
                return None;
            }
            for (&symbol, &version) in &ssa.defs {
                let name = unit.ssa.var_name(symbol);
                let fact = match unit.existence(symbol, ExistencePoint::Version(version)) {
                    FactView::Domain(DomainFact::Existence(fact)) => fact,
                    _ => Existence::MayBound,
                };
                self.write(name, fact)?;
            }
            if !traits.contains(Traits::PURE) {
                // It may run code that writes a global.
                self.existence.retain(|name, _| !name.starts_with("::"));
            }
        }
        Some(())
    }
}

impl Cells<'_> {
    /// The local and the namespace variable that `global name`, `variable name`
    /// or `upvar #0 name local` links.
    fn global_link<'a>(
        &self,
        alias: &'a tcl_registry::VariableCellAliasTransition,
        registry: &CommandRegistry,
    ) -> Option<(&'a str, String)> {
        let (namespace, variable) = match &alias.target {
            VariableAliasTarget::CallerSelectedFrame {
                frame: CallerFrameSelection::Explicit(level),
                variable,
            } if FrameLevel::parse_in(level.literal()?, registry)? == FrameLevel::Absolute(0) => {
                ("::", variable)
            }
            VariableAliasTarget::Global { variable } => ("::", variable),
            VariableAliasTarget::CurrentNamespace { variable } => (&*self.namespace, variable),
            _ => return None,
        };
        let local = alias.local.literal()?;
        let target = variable.literal()?;
        let target = if namespace == "::" {
            crate::naming::root_variable_spelling(target)
        } else {
            target
        };
        let base = split_element_ref(target).map_or(target, |(base, _)| base);
        let separator = if namespace == "::" { "" } else { "::" };
        (local_name(local) && local_name(base))
            .then(|| (local, format!("{namespace}{separator}{target}")))
    }
}

/// The block that each run goes to from `from`, and to which it comes from
/// nowhere else: past a constant condition (`if 1 {…}`), too.
fn only_next(unit: &FunctionUnit, from: BlockId) -> Option<BlockId> {
    if let Terminator::Branch { condition, .. } = unit.cfg.blocks.get(&from)?.terminator.as_ref()?
        && expr_text(condition).contains(['$', '['])
    {
        return None;
    }
    let edges = &unit.sccp.executable_edges;
    let mut to = edges.iter().filter(|edge| edge.0 == from);
    let (_, next) = *to.next().filter(|_| to.next().is_none())?;
    let sole = edges.iter().filter(|edge| edge.1 == next).count() == 1;
    (sole && next != unit.cfg.entry).then_some(next)
}

fn exact_link<'a>(
    alias: &'a tcl_registry::VariableCellAliasTransition,
    registry: &CommandRegistry,
) -> Option<(&'a str, &'a str)> {
    let VariableAliasTarget::CallerSelectedFrame {
        frame: CallerFrameSelection::Explicit(level),
        variable,
    } = &alias.target
    else {
        return None;
    };
    let level = FrameLevel::parse_in(level.literal()?, registry)?;
    let (local, target) = (alias.local.literal()?, variable.literal()?);
    let base = split_element_ref(target).map_or(target, |(base, _)| base);
    (level.is_current_frame() && local_name(local) && local_name(base)).then_some((local, target))
}

/// `aliases` without the links to a name of this very frame that a script
/// makes in it (`time {upvar 0 b a}`), where nothing binds the name linked
/// to: such a link leaves both unset.
pub(in crate::analyser::diagnostics) fn without_unset_links<'a>(
    aliases: &'a HashSet<String>,
    unit: &FunctionUnit,
    bound: impl Fn(&str) -> bool,
    registry: &CommandRegistry,
) -> Cow<'a, HashSet<String>> {
    let is_link =
        |statement: &Statement| statement.synthetic_marker() == Some(SyntheticMarker::FrameLink);
    let statements = unit.ssa.blocks.values().flat_map(|block| &block.statements);
    if !statements
        .clone()
        .any(|statement| is_link(&statement.statement))
    {
        return Cow::Borrowed(aliases);
    }
    let mut kept = HashSet::new();
    let mut unset = HashSet::new();
    let defined: HashSet<&str> = statements
        .clone()
        .flat_map(|statement| statement.defs.keys())
        .map(|&symbol| unit.ssa.var_name(symbol))
        .map(|name| split_element_ref(name).map_or(name, |(base, _)| base))
        .collect();
    for statement in statements {
        let statement = &statement.statement;
        let Statement::Call { command, args, .. } = statement else {
            continue;
        };
        let link = is_link(statement)
            .then(|| only_link(statement, registry))
            .flatten()
            .filter(|(_, target)| {
                let base = split_element_ref(target).map_or(target.as_str(), |(base, _)| base);
                !defined.contains(base) && !aliases.contains(base) && !bound(base)
            });
        if let Some((local, _)) = link {
            unset.insert(local);
        } else {
            let mut locals = crate::var_scoping::scope_alias_local_indices(registry, command, args);
            locals.extend(crate::lowering::variable_trace_write_indices(
                registry, command, args,
            ));
            kept.extend(
                locals
                    .into_iter()
                    .filter_map(|index| args.get(index).cloned()),
            );
        }
    }
    unset.retain(|local| !kept.contains(local));
    Cow::Owned(aliases.difference(&unset).cloned().collect())
}

/// The local and the target of a statement that makes one link in its frame.
fn only_link(statement: &Statement, registry: &CommandRegistry) -> Option<(String, String)> {
    let facts = crate::var_escape::helpers::invocation_facts(statement, registry)?;
    let [fact] = facts.state_transitions.declared()?.facts() else {
        return None;
    };
    let StateTransition::VariableCellAlias(alias) = &fact.transition else {
        return None;
    };
    let (local, target) = exact_link(alias, registry)?;
    Some((local.to_owned(), target.to_owned()))
}

fn local_name(name: &str) -> bool {
    crate::naming::is_bare_var_name(name) && !name.contains("::")
}
