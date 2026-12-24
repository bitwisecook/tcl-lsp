//! What the scripts inside a statement's substitutions leave in the names they
//! write (`puts [if $c {set l 4}]`).
//!
//! Each script is solved as the plain statements it holds: lowered, given its
//! own SSA form and constants, and run through the same transfer, so a write
//! inside a substitution is judged as the same write outside one.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rustc_hash::FxHashMap;
use tcl_registry::value_transfer::{BindingKind, Existence};

use super::{TaintCtx, TaintIndex, TaintLattice, Traits, arg_var_names, solve_taints, var_taint};
use crate::analyses::LatticeValue;
use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::Statement;
use crate::naming::normalise_var_name;
use crate::rendered_properties::RenderedValueProps;
use crate::sccp::SccpResult;
use crate::ssa::{SsaFunction, Symbol, ValueKey, Version};

/// The [`NestedScripts`] of each statement of a function that an analysis has
/// asked for, kept with the function: they follow from it alone, so a copy
/// starts empty and equality ignores them.
#[derive(Default)]
pub(crate) struct NestedCache(Mutex<FxHashMap<(BlockId, usize), Option<Arc<NestedScripts>>>>);

impl Clone for NestedCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for NestedCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for NestedCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NestedCache")
    }
}

/// The scripts inside one statement's substitutions, in evaluation order.
pub(super) struct NestedScripts {
    scripts: Vec<NestedScript>,
    /// The names the statement also writes, or passes by name, itself.
    own: BTreeSet<String>,
    /// Whether the statement's own write replaces what a script stored.
    own_replaces: bool,
}

/// One bracketed script, solved as a function whose last statement reads each
/// name the script may write.
struct NestedScript {
    text: String,
    cfg: CfgFunction,
    ssa: SsaFunction,
    sccp: SccpResult,
    rendered: HashMap<ValueKey, RenderedValueProps>,
    index: TaintIndex,
    /// The version each written name has at the end; `None` where the script
    /// never gets there.
    left: Option<Vec<(String, Symbol, Version)>>,
    /// Whether the expression around the script may skip it.
    may_skip: bool,
    solved: Mutex<Option<Solved>>,
}

/// The last solution of a script, with the solve and the entry it is for.
struct Solved {
    pass: u64,
    entry: Vec<TaintLattice>,
    left: Vec<(String, TaintLattice)>,
}

/// A number for one solve of a function, whose inputs another may not share.
pub(super) fn next_pass() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Where a statement with nested scripts stands.
#[derive(Clone, Copy)]
pub(super) struct Host<'a> {
    pub(super) ssa: &'a SsaFunction,
    pub(super) uses: &'a HashMap<Symbol, Version>,
    /// The statement whose words hold the scripts.
    pub(super) at: (BlockId, usize),
    /// Where that statement's effects start: it, or the definition point
    /// ahead of it.
    pub(super) from: usize,
    /// The function's constants, where a solve asks.
    pub(super) solve: Option<(&'a SccpResult, &'a CfgFunction)>,
}

impl Host<'_> {
    /// The constants the names hold where the script starts.
    fn constants(self) -> HashMap<(String, Version), LatticeValue> {
        let Some((sccp, _)) = self.solve else {
            return HashMap::new();
        };
        self.uses
            .iter()
            .filter_map(|(&var, &version)| {
                let value = sccp.values.get(&(var, version))?;
                matches!(value, LatticeValue::Const(_))
                    .then(|| ((self.ssa.var_name(var).to_owned(), 0), value.clone()))
            })
            .collect()
    }

    /// Those of `names` bound as scalars where the script starts, and those
    /// that may or may not be bound there.
    fn bindings(self, names: &[String]) -> (Vec<String>, HashSet<String>) {
        let mut bound = Vec::new();
        let mut unknown = HashSet::new();
        for name in names {
            let fact = self.solve.and_then(|(sccp, _)| {
                sccp.existence_before(self.at.0, self.from, self.ssa.var_symbol(name)?)
            });
            match fact {
                Some(Existence::Bound(BindingKind::Scalar)) => bound.push(name.clone()),
                Some(Existence::Unbound) => {}
                _ => {
                    unknown.insert(name.clone());
                }
            }
        }
        (bound, unknown)
    }
}

impl NestedScripts {
    /// The scripts of `stmt`, the statement at `host`, or `None` where no body
    /// among them writes.
    pub(super) fn of(stmt: &Statement, host: Host<'_>, ctx: TaintCtx<'_>) -> Option<Arc<Self>> {
        let cache = &host.ssa.nested.0;
        let known = cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&host.at)
            .cloned();
        known.unwrap_or_else(|| {
            let scripts = Self::build(stmt, host, ctx).map(Arc::new);
            cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(host.at, scripts.clone());
            scripts
        })
    }

    fn build(stmt: &Statement, host: Host<'_>, ctx: TaintCtx<'_>) -> Option<Self> {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(ctx.depth) {
            return None;
        }
        let registry = ctx.registry;
        let texts = crate::ir_helpers::bracket_scripts(stmt, registry);
        if texts.is_empty() {
            return None;
        }
        let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
        let mut names = BTreeSet::new();
        let mut in_body = false;
        for (position, command) in embedded.all_commands().enumerate() {
            let written =
                crate::ir_helpers::variable_write_effects_from_commands([command], registry).names;
            in_body |= !written.is_empty() && embedded.is_in_body(position);
            names.extend(written);
        }
        if !in_body {
            return None;
        }
        let (own, own_replaces) = match stmt {
            Statement::AssignConst { name, .. }
            | Statement::AssignValue { name, .. }
            | Statement::AssignExpr { name, .. } => (
                std::iter::once(normalise_var_name(name).to_owned()).collect(),
                true,
            ),
            Statement::Incr { name, .. } => (
                std::iter::once(normalise_var_name(name).to_owned()).collect(),
                false,
            ),
            Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. } => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                if registry.get(command).is_some() {
                    let named = registry
                        .arg_indices_for_role(command, &refs, tcl_registry::ArgRole::VarWrite)
                        .into_iter()
                        .filter_map(|index| args.get(index).cloned())
                        .collect();
                    let keeps = Traits::READS_BEFORE_WRITE | Traits::CONDITIONAL_VARIABLE_WRITE;
                    (
                        named,
                        !registry.call_traits(command, &refs).intersects(keeps),
                    )
                } else {
                    (args.iter().cloned().collect(), false)
                }
            }
            _ => (BTreeSet::new(), false),
        };
        let scripts = texts
            .into_iter()
            .map(|(text, may_skip)| NestedScript::new(text, may_skip, &names, host, ctx))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            scripts,
            own,
            own_replaces,
        })
    }

    /// The taint of `name` after the statement, given what the scripts leave
    /// in it and what the statement's own words say.
    pub(super) fn after(
        &self,
        name: &str,
        left: TaintLattice,
        own: impl FnOnce() -> TaintLattice,
    ) -> TaintLattice {
        if !self.own.contains(name) {
            left
        } else if self.own_replaces {
            own()
        } else {
            left.join(own())
        }
    }

    /// The taint the scripts leave in each name they write.
    pub(super) fn leave<S: std::hash::BuildHasher>(
        &self,
        uses: &HashMap<Symbol, Version>,
        taints: &HashMap<ValueKey, TaintLattice, S>,
        ctx: TaintCtx<'_>,
    ) -> FxHashMap<String, TaintLattice> {
        let mut found: FxHashMap<String, TaintLattice> = FxHashMap::default();
        for script in &self.scripts {
            let held = |name: &str| {
                found
                    .get(name)
                    .copied()
                    .unwrap_or_else(|| var_taint(name, uses, taints, ctx.ssa))
            };
            let entry: Vec<TaintLattice> = script
                .ssa
                .var_names()
                .iter()
                .map(|name| held(name))
                .collect();
            let left: Vec<(String, TaintLattice)> = script
                .solve(&entry, ctx)
                .into_iter()
                .map(|(name, taint)| {
                    let taint = if script.may_skip {
                        taint.join(held(&name))
                    } else {
                        taint
                    };
                    (name, taint)
                })
                .collect();
            found.extend(left);
        }
        found
    }

    /// Whether the statement reads the value `name` held before it: its own
    /// words do, or a script does before it replaces that value.
    pub(super) fn reads_entry<'t>(
        &self,
        name: &str,
        words: impl Iterator<Item = &'t String>,
        ctx: TaintCtx<'_>,
    ) -> bool {
        let written = |script: &NestedScript| {
            script.left.as_ref().is_none_or(|left| {
                left.iter()
                    .any(|(var, _, version)| var == name && *version != 0)
            })
        };
        if self.own.contains(name) || !self.scripts.iter().any(written) {
            return true;
        }
        let lexer = ctx.lexer_config();
        let outside = |word: &String| {
            let mut rest = word.clone();
            for script in &self.scripts {
                rest = rest.replacen(&script.text, "", 1);
            }
            arg_var_names(&rest, lexer).contains(name)
        };
        if words.into_iter().any(outside) {
            return true;
        }
        for script in &self.scripts {
            if script.reads_entry(name, ctx) {
                return true;
            }
            if written(script) && !script.may_skip {
                return false;
            }
        }
        false
    }
}

impl NestedScript {
    fn new(
        text: String,
        may_skip: bool,
        names: &BTreeSet<String>,
        host: Host<'_>,
        ctx: TaintCtx<'_>,
    ) -> Option<Self> {
        let registry = ctx.registry;
        let dialect = registry.profile();
        let config = tcl_lexer::LexerConfig::for_profile(dialect);
        let mut source = format!("{text}\n\nlist");
        for name in names.iter().filter(|name| !name.contains(['{', '}', '\\'])) {
            source.push_str(" ${");
            source.push_str(name);
            source.push('}');
        }
        let module = crate::lowering::lower_to_ir_with_dialect(&source, registry, config, dialect);
        let mut cfg = crate::cfg_builder::build_cfg_with_registry_and_config(
            &module, false, registry, config,
        )
        .top_level;
        if let Some((_, function)) = host.solve {
            cfg.top_level = function.top_level;
            cfg.root_frame = function.root_frame;
            cfg.variable_namespace
                .clone_from(&function.variable_namespace);
        }
        if crate::ssa::is_complexity_guarded(&cfg) {
            return None;
        }
        let mut ssa = crate::ssa::build_ssa_for_entry(&cfg, registry, config, None);
        let constants = host.constants();
        let (bound, unknown) = host.bindings(ssa.var_names());
        let computed = crate::dynamic_names::dynamic_name_barrier_from(
            &cfg,
            crate::dynamic_names::DynamicNameBarrier::default(),
            registry,
            config,
        );
        let mutations = crate::command_binding::scan_module_command_mutations(&module, registry);
        let sccp = crate::sccp::sccp_with_builtin_folds(
            &cfg,
            &ssa,
            Some(&constants),
            crate::tcl_expr_eval::FoldPolicy::from_registry(registry),
            &HashSet::new(),
            crate::sccp::TraceInputs {
                registry,
                traced_variables: &module.traced_variables,
                has_dynamic_variable_trace: module.has_dynamic_variable_trace
                    || computed.writes
                    || computed.destroys,
                deferred_writes: &module.deferred_writes,
                analysis_context: None,
                existence: Some(crate::sccp::ExistenceEntry {
                    params: &bound,
                    object_state: Some(&unknown),
                    initial_global: false,
                    connection_scoped: None,
                    dynamic_trace: module.has_dynamic_variable_trace || module.deferred_writes.any,
                    config,
                    caller_places: None,
                }),
            },
            Some(crate::sccp::BuiltinFoldInputs {
                registry,
                mutations: &mutations,
                dialect: None,
                defining_class: None,
                registry_engine: false,
                trust: crate::sccp::FoldTrust::ObservedBindings,
                proven_pure_parameters: false,
            }),
        );
        crate::cell_reads::restrict_to_edges(&cfg, &mut ssa, registry, &sccp.executable_edges);
        let rendered =
            crate::rendered_properties::propagate_rendered_props(&cfg, &ssa, &sccp, registry);
        let end = end_offset(&text);
        let left = ssa
            .blocks
            .iter()
            .filter(|(id, _)| sccp.executable_blocks.contains(id))
            .flat_map(|(_, block)| &block.statements)
            .find(|stmt| stmt.statement.span().start() == end)
            .map(|stmt| {
                let version = |name: &String| {
                    let var = ssa.var_symbol(name)?;
                    Some((name.clone(), var, *stmt.uses.get(&var)?))
                };
                names.iter().filter_map(version).collect()
            });
        let index = TaintIndex::new(&cfg, &ssa);
        Some(Self {
            text,
            cfg,
            ssa,
            sccp,
            rendered,
            index,
            left,
            may_skip,
            solved: Mutex::new(None),
        })
    }

    /// What the script leaves in the names it writes, entered with `entry`,
    /// the taint of each of its names.
    fn solve(&self, entry: &[TaintLattice], ctx: TaintCtx<'_>) -> Vec<(String, TaintLattice)> {
        if let Some(solved) = self
            .solved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            && solved.pass == ctx.pass
            && solved.entry == entry
        {
            return solved.left.clone();
        }
        let Some(left) = &self.left else {
            // Nothing after the statement runs.
            return Vec::new();
        };
        let mut taints: HashMap<ValueKey, TaintLattice> = self
            .ssa
            .var_names()
            .iter()
            .zip(entry)
            .filter(|(_, taint)| taint.is_tainted())
            .filter_map(|(name, taint)| Some(((self.ssa.var_symbol(name)?, 0), *taint)))
            .collect();
        solve_taints(
            (&self.cfg, &self.ssa, &self.sccp),
            &self.index,
            TaintCtx {
                ssa: &self.ssa,
                depth: ctx.depth + 1,
                ..ctx
            },
            Some(&self.rendered),
            &mut taints,
        );
        let left: Vec<(String, TaintLattice)> = left
            .iter()
            .filter(|(_, _, version)| *version != 0)
            .map(|(name, var, version)| {
                let taint = taints.get(&(*var, *version)).copied();
                (name.clone(), taint.unwrap_or(TaintLattice::clean()))
            })
            .collect();
        *self.solved.lock().unwrap_or_else(PoisonError::into_inner) = Some(Solved {
            pass: ctx.pass,
            entry: entry.to_vec(),
            left: left.clone(),
        });
        left
    }

    /// Whether `stmt` is the read this module put after the script.
    fn is_end(&self, stmt: &Statement) -> bool {
        stmt.span().start() == end_offset(&self.text)
    }

    /// Whether a command of the script reads the value `name` held before it.
    fn reads_entry(&self, name: &str, ctx: TaintCtx<'_>) -> bool {
        let Some(var) = self.ssa.var_symbol(name) else {
            return false;
        };
        let ctx = TaintCtx {
            ssa: &self.ssa,
            depth: ctx.depth + 1,
            ..ctx
        };
        let grammar = ctx
            .dialect
            .map_or_else(tcl_dialect::LexerGrammar::default, |profile| {
                profile.grammar
            });
        let mut scanner = crate::var_refs::VarReferenceScanner::with_config(
            crate::var_refs::VarScanOptions::default(),
            ctx.lexer_config(),
        );
        self.sccp.executable_blocks.iter().any(|id| {
            let Some(block) = self.ssa.blocks.get(id) else {
                return false;
            };
            let in_statement = block.statements.iter().enumerate().any(|(index, stmt)| {
                if stmt.uses.get(&var) != Some(&0) || self.is_end(&stmt.statement) {
                    return false;
                }
                let host = Host {
                    ssa: &self.ssa,
                    uses: &stmt.uses,
                    at: (*id, index),
                    from: index,
                    solve: Some((&self.sccp, &self.cfg)),
                };
                match NestedScripts::of(&stmt.statement, host, ctx) {
                    Some(nested) => {
                        nested.reads_entry(name, statement_words(&stmt.statement).iter(), ctx)
                    }
                    None => crate::ssa::uses_of(&stmt.statement, &mut scanner, ctx.registry)
                        .iter()
                        .any(|used| used == name),
                }
            });
            in_statement
                || matches!(
                    self.cfg.blocks.get(id).and_then(|block| block.terminator.as_ref()),
                    Some(Terminator::Branch { condition, .. })
                        if block.exit_versions.get(&var).copied().unwrap_or(0) == 0
                            && condition.vars_with_grammar(grammar).iter().any(|used| used == name)
                )
        })
    }
}

/// Where the read after a script of `text` starts.
fn end_offset(text: &str) -> u32 {
    u32::try_from(text.len() + 2).unwrap_or(u32::MAX)
}

fn statement_words(stmt: &Statement) -> &[String] {
    match stmt {
        Statement::Call { args, .. } | Statement::Barrier { args, .. } => args,
        Statement::AssignValue { value, .. } => std::slice::from_ref(value),
        _ => &[],
    }
}
