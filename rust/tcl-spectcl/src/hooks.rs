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

//! The seam between the loader and the hook host: pack-declared hook bodies
//! become live function pointers on the specs a workspace installs.
//!
//! The loader ([`crate::loader`]) reads a `const_fold { … }` body as text and
//! installs its family's **abstention** on the spec — the pre-host behaviour,
//! and the answer a crashed or quarantined hook still gives. This module is
//! what turns that into behaviour, and it exists here rather than in either
//! neighbour because it is the only place that owns both sides: the loader
//! depends on no host type, the host ([`tcl_spec_hooks`]) depends on no loader
//! type, and `tcl-spectcl` already depends on `tcl-registry`, which hosts the
//! [`pack_hooks`] slot table both of them speak through.
//!
//! ## Two lifetimes, deliberately different
//!
//! A hook has a *process*-wide half and a *thread*-local half, and getting
//! them the wrong way round is the one bug this module is shaped to prevent:
//!
//! - **The slot is process-wide.** [`pack_hooks::allocate`] hands out a
//!   [`HookSlot`] whose thunk is baked into a leaked `&'static CommandSpec`
//!   that every thread reads. So slots are allocated **once per pack-set
//!   content key** ([`plan_for`]) and memoised — reinstalling the same packs,
//!   or installing them into a second dialect profile, reuses the same slots
//!   rather than burning a fresh one out of the 64 a family has.
//! - **The host is per thread.** A [`HookHost`](tcl_spec_hooks::HookHost) owns
//!   VM instances, which are not `Send`, so [`ensure_thread_host`] gives
//!   each thread its own, built when the thread first calls a hook and bound
//!   to the slots the plan already assigned ([`HookProgram::with_slot`]). A thread that never calls it keeps
//!   abstaining, which is exactly a build with no packs loaded.
//!
//! ## What crosses
//!
//! Only bodies. A `-native ID` names engine code the pack cannot supply and a
//! derivation keyword (`from-manufacturers`, `clause_grammar`) is the loader's
//! own business; both keep the loader's installed behaviour untouched.
//!
//! ## What a workspace must be trusted for
//!
//! A body runs only for a pack whose provenance lets it
//! ([`hook_bodies_run`]): in a workspace the editor has not marked trusted,
//! [`plan_for`] allocates the pack's bodies no slot, so [`specialise`] leaves
//! the loader's abstaining placeholder — the abstention a declared-but-unbound
//! hook gives — while every declarative fact the pack states is installed as
//! before. The same list, [`dormant_hooks`], is what the load reports on the
//! pack file (`docs/design/compiler/registry-consumer-contracts.md` § *Ruling
//! — trust gates execution, not authority*).

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use tcl_dialect::model::Provenance;
use tcl_registry::hover::{OptionArity, OptionSpec, OptionValue};
use tcl_registry::pack_hooks::{self, HookAnswer, HookCall, HookFamily, HookSlot, PackHookHost};
use tcl_registry::spec::{CommandSpec, SubCommand};
use tcl_registry::value_transfer::{DeclaredSemantics, SemanticsDeclaration};
use tcl_spec_hooks::{HookOwner, HookProgram, PackPrograms, tclvm_host};

use crate::loader::{HookDecl, HookOwner as DeclOwner, HookSource, PackCommand};
use crate::pack::PackSet;

// The adapter: HookDecl → HookProgram

/// Every hook **body** `commands` declare, beside the command it hangs off:
/// what the host would run. A `-native ID` names engine code the pack cannot
/// supply and a derivation keyword is the loader's own business, so neither
/// is one. [`programs_of`] and [`dormant_hooks`] both read this, so the hooks
/// a trusted workspace runs are exactly the ones an untrusted one reports.
fn bodies(commands: &[PackCommand]) -> impl Iterator<Item = (&PackCommand, &HookDecl)> {
    commands.iter().flat_map(|command| {
        command
            .hooks
            .iter()
            .filter(|hook| matches!(hook.source, HookSource::Body { .. }))
            .map(move |hook| (command, hook))
    })
}

/// One pack's declared hook **bodies**, as the host takes them.
///
/// The whole bridge between the two crates, and deliberately small: a
/// `HookDecl` carries where it was parsed from, a `HookProgram` carries only
/// what the calling convention needs.
#[must_use]
pub fn programs_of(
    pack: &str,
    dsl_version: &str,
    content_hash: &str,
    commands: &[PackCommand],
) -> PackPrograms {
    let mut programs = PackPrograms::new(pack);
    dsl_version.clone_into(&mut programs.dsl_version);
    content_hash.clone_into(&mut programs.content_hash);
    for (command, hook) in bodies(commands) {
        let HookSource::Body {
            params,
            body,
            inputs,
        } = &hook.source
        else {
            continue;
        };
        programs.programs.push(HookProgram {
            command: command.spec.name.to_owned(),
            owner: owner_of(&hook.owner),
            family: hook.family,
            parameters: params.clone(),
            body: body.clone(),
            inputs: inputs.clone(),
            slot: None,
            // A declared implementation answers for the release the call is
            // analysed under, so its body runs on an engine pinned to that
            // release.
            release_pinned: hook.family == HookFamily::Evaluate,
        });
    }
    programs
}

// Execution gated on trust

/// Whether a pack hook body of `provenance` runs — the execution half of the
/// trust ruling (`docs/design/compiler/registry-consumer-contracts.md`
/// § *Ruling — trust gates execution, not authority*).
///
/// Only a workspace the editor has not marked trusted holds its bodies
/// dormant: a body runs per query on words the analysed document supplies,
/// so it is the one pack surface whose inputs an untrusted workspace would
/// choose. A Spec Studio override is untrusted for registration (it may not
/// `-override` a compiled name) but runs — it is the author's own live edit,
/// and its bodies answering is what the studio shows. Authority reads none
/// of this: a dormant pack's declarative facts reach the registry unchanged.
#[must_use]
pub fn hook_bodies_run(provenance: Provenance) -> bool {
    provenance != Provenance::WorkspaceUntrusted
}

/// A declared hook body that does not run, because its pack's provenance
/// holds it dormant ([`hook_bodies_run`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DormantHook {
    /// The pack that declares it.
    pub pack: String,
    /// The command it hangs off.
    pub command: String,
    /// The field it would fill (`const_fold`, `options.arity_hook`,
    /// `state_transitions.resolver`, `evaluate`, …).
    pub field: &'static str,
    /// The file that declares it — the merge's record on the command, empty
    /// for a pack evaluated from a source with no path.
    pub file: PathBuf,
    /// The line of the row that declares it ([`HookDecl::line`]).
    pub line: u32,
}

/// The hook bodies `commands` declare that stay dormant for a pack named
/// `pack` of `provenance`: every one when its bodies do not run, none
/// otherwise. What the load reports ([`crate::pack::PackNotice::dormant`])
/// and what [`HookPlan::dormant`] lists.
#[must_use]
pub fn dormant_hooks(
    pack: &str,
    commands: &[PackCommand],
    provenance: Provenance,
) -> Vec<DormantHook> {
    if hook_bodies_run(provenance) {
        return Vec::new();
    }
    bodies(commands)
        .map(|(command, hook)| DormantHook {
            pack: pack.to_owned(),
            command: command.spec.name.to_owned(),
            field: hook.field,
            file: command.file.clone(),
            line: hook.line,
        })
        .collect()
}

fn owner_of(owner: &DeclOwner) -> HookOwner {
    match owner {
        DeclOwner::Command => HookOwner::Command,
        DeclOwner::Subcommand(name) => HookOwner::Subcommand(name.clone()),
        DeclOwner::Option { subcommand, option } => HookOwner::Option {
            subcommand: subcommand.clone(),
            option: option.clone(),
        },
    }
}

// The plan: one slot assignment per pack-set content

/// One pack set's hook bodies with the process-wide slot each is bound to.
///
/// Built once per [`PackSet::key`] and shared: the same content installed into
/// three dialect profiles, or reinstalled after a no-op reload, gets the same
/// slots, so the 64-per-family budget is spent on distinct pack *content*
/// rather than on how often it is asked for.
#[derive(Debug, Clone, Default)]
pub struct HookPlan {
    packs: Vec<PackPrograms>,
    dormant: Vec<DormantHook>,
}

impl HookPlan {
    /// One [`PackPrograms`] per pack whose bodies run, each program carrying
    /// its slot — what a thread's host loads. A pack whose bodies are dormant
    /// has none here: its hooks are in [`Self::dormant`].
    #[must_use]
    pub fn packs(&self) -> &[PackPrograms] {
        &self.packs
    }

    /// Every body the plan allocated no slot because its pack's workspace is
    /// untrusted ([`dormant_hooks`]) — what `spectcl_check` reports.
    #[must_use]
    pub fn dormant(&self) -> &[DormantHook] {
        &self.dormant
    }

    /// `true` when no pack has a hook body to run, which is the common case
    /// and the one that costs nothing. Dormant bodies do not count: a host
    /// would have nothing to serve for them.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.packs.iter().all(|pack| pack.programs.is_empty())
    }

    /// Every slot bound for `command`, as `(pack, owner, family, slot)`.
    fn bindings_for<'a>(&'a self, command: &'a str) -> impl Iterator<Item = Binding<'a>> + 'a {
        self.packs.iter().flat_map(move |pack| {
            pack.programs.iter().filter_map(move |program| {
                (program.command == command)
                    .then(|| {
                        program
                            .slot
                            .map(|slot| (pack.pack.as_str(), &program.owner, program.family, slot))
                    })
                    .flatten()
            })
        })
    }
}

type Binding<'a> = (&'a str, &'a HookOwner, HookFamily, HookSlot);

/// The slot assignment for `packs`, allocated once per content key.
#[must_use]
pub fn plan_for(packs: &PackSet) -> Arc<HookPlan> {
    static PLANS: LazyLock<Mutex<HashMap<u64, Arc<HookPlan>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    static EMPTY: LazyLock<Arc<HookPlan>> = LazyLock::new(|| Arc::new(HookPlan::default()));

    if packs.key == 0 || packs.is_empty() {
        return Arc::clone(&EMPTY);
    }
    let mut plans = match PLANS.lock() {
        Ok(plans) => plans,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(plan) = plans.get(&packs.key) {
        return Arc::clone(plan);
    }
    let hash = format!("{:016x}", packs.key);
    let mut built = HookPlan::default();
    for pack in &packs.packs {
        // An untrusted workspace's bodies get no slot, so `specialise` leaves
        // the loader's abstaining placeholder on each field and no host ever
        // sees the text. The pack's declarative facts install regardless.
        let provenance = pack.provenance();
        if !hook_bodies_run(provenance) {
            built
                .dormant
                .extend(dormant_hooks(&pack.name, &pack.commands, provenance));
            continue;
        }
        let mut programs = programs_of(&pack.name, &pack.dsl_version, &hash, &pack.commands);
        // A family with no slots left installs no hook at all: the command
        // keeps its declarative facts, which is the documented degradation and
        // is cheaper than an abstaining call per query.
        programs.programs.retain_mut(|program| {
            // Keyed on the hook's identity — pack, command, owner, family —
            // not on the pack's content, so re-editing a pack rebinds the
            // slots it already holds instead of spending fresh ones out of the
            // 64 a family has. See `pack_hooks::allocate_stable`.
            let identity = format!(
                "{}\u{0}{}\u{0}{}",
                pack.name,
                program.command,
                program.owner.subcommand().unwrap_or("")
            );
            match pack_hooks::allocate_stable(program.family, &identity, &program.inputs) {
                Some(slot) => {
                    program.slot = Some(slot);
                    true
                }
                None => false,
            }
        });
        built.packs.push(programs);
    }
    let plan = Arc::new(built);
    plans.insert(packs.key, Arc::clone(&plan));
    plan
}

// Specialising a loaded spec with its slots' thunks

/// `command`'s spec with each declared hook body's thunk in place of the
/// loader's abstaining placeholder.
///
/// The thunk is an ordinary function pointer of the family's shipped type, so
/// every consumer downstream — the optimiser's const-subst engine, the
/// analyser's role walk, `hover.rs`'s option scanner — keeps reading the same
/// field it always read.
#[must_use]
pub fn specialise(command: &PackCommand, plan: &HookPlan) -> &'static CommandSpec {
    let spec = command.spec;
    let bindings: Vec<Binding<'_>> = plan.bindings_for(spec.name).collect();
    if bindings.is_empty() {
        return spec;
    }
    let mut out: CommandSpec = spec.clone();
    for &(pack, owner, family, slot) in &bindings {
        if matches!(owner, HookOwner::Command) {
            bind_command(&mut out, pack, family, slot);
        }
    }
    if bindings.iter().any(|(_, owner, ..)| {
        matches!(
            owner,
            HookOwner::Option {
                subcommand: None,
                ..
            }
        )
    }) {
        let mut options: Vec<OptionSpec> = out.options.to_vec();
        for &(_, owner, _, slot) in &bindings {
            if let HookOwner::Option {
                subcommand: None,
                option,
            } = owner
            {
                bind_option(&mut options, option, slot);
            }
        }
        out.options = Box::leak(options.into_boxed_slice());
    }
    if bindings
        .iter()
        .any(|(_, owner, ..)| owner.subcommand().is_some())
    {
        let mut subs: Vec<SubCommand> = out.subcommands.to_vec();
        for sub in &mut subs {
            bind_subcommand(sub, &bindings);
        }
        out.subcommands = Box::leak(subs.into_boxed_slice());
    }
    Box::leak(Box::new(out))
}

/// `declaration` with its declared implementation's body bound to `slot`
/// and its identity naming `pack`; any other declaration unchanged.
fn bind_semantics(
    declaration: SemanticsDeclaration,
    pack: &str,
    slot: HookSlot,
) -> SemanticsDeclaration {
    let SemanticsDeclaration::Declared(semantics) = declaration else {
        return declaration;
    };
    let Some(declared) = semantics.as_declared() else {
        return declaration;
    };
    let bound: &'static DeclaredSemantics = Box::leak(Box::new(
        declared.bound(crate::loader::leak_str(pack), slot),
    ));
    SemanticsDeclaration::Declared(bound)
}

fn bind_command(spec: &mut CommandSpec, pack: &str, family: HookFamily, slot: HookSlot) {
    match family {
        HookFamily::ArgRoleResolver => {
            spec.arg_role_resolver = pack_hooks::arg_role_resolver_fn(slot);
        }
        HookFamily::CommandPrefixResolver => {
            spec.command_prefix_resolver = pack_hooks::command_prefix_resolver_fn(slot);
        }
        HookFamily::ScriptTimingResolver => {
            spec.script_timing_resolver = pack_hooks::script_timing_resolver_fn(slot);
        }
        HookFamily::ConstFold => spec.const_fold = pack_hooks::const_fold_fn(slot),
        HookFamily::ConstFoldVersioned => {
            spec.const_fold_versioned = pack_hooks::const_fold_versioned_fn(slot);
        }
        HookFamily::TaintSinkGate => spec.taint_sink_gate = pack_hooks::taint_sink_gate_fn(slot),
        HookFamily::ContextGate => spec.context_gate = pack_hooks::context_gate_fn(slot),
        HookFamily::LiteralArgumentValidator => {
            spec.literal_argument_validator = pack_hooks::literal_argument_validator_fn(slot);
        }
        HookFamily::ClauseShapeCheck => {
            spec.clause_shape_check = pack_hooks::clause_shape_check_fn(slot);
        }
        HookFamily::Constraints => spec.constraints = pack_hooks::constraints_fn(slot),
        HookFamily::Evaluate => spec.semantics = bind_semantics(spec.semantics, pack, slot),
        HookFamily::StateTransitionResolver => {
            bind_transition_resolver(spec.state_transitions.as_mut(), slot);
        }
        // An option's `-arity-hook` never hangs off the command itself.
        HookFamily::OptionArity => {}
    }
}

fn bind_subcommand(sub: &mut SubCommand, bindings: &[Binding<'_>]) {
    let mut options: Option<Vec<OptionSpec>> = None;
    for &(pack, owner, family, slot) in bindings {
        if owner.subcommand() != Some(sub.name) {
            continue;
        }
        match owner {
            HookOwner::Subcommand(_) => match family {
                HookFamily::ArgRoleResolver => {
                    sub.arg_role_resolver = pack_hooks::arg_role_resolver_fn(slot);
                }
                HookFamily::CommandPrefixResolver => {
                    sub.command_prefix_resolver = pack_hooks::command_prefix_resolver_fn(slot);
                }
                HookFamily::ScriptTimingResolver => {
                    sub.script_timing_resolver = pack_hooks::script_timing_resolver_fn(slot);
                }
                HookFamily::ConstFold => sub.const_fold = pack_hooks::const_fold_fn(slot),
                HookFamily::ConstFoldVersioned => {
                    sub.const_fold_versioned = pack_hooks::const_fold_versioned_fn(slot);
                }
                HookFamily::LiteralArgumentValidator => {
                    sub.literal_argument_validator =
                        pack_hooks::literal_argument_validator_fn(slot);
                }
                HookFamily::Constraints => sub.constraints = pack_hooks::constraints_fn(slot),
                HookFamily::Evaluate => {
                    sub.semantics = bind_semantics(sub.semantics, pack, slot);
                }
                HookFamily::StateTransitionResolver => {
                    bind_transition_resolver(sub.state_transitions.as_mut(), slot);
                }
                // The loader declares no other family on a subcommand row.
                HookFamily::TaintSinkGate
                | HookFamily::ContextGate
                | HookFamily::ClauseShapeCheck
                | HookFamily::OptionArity => {}
            },
            HookOwner::Option { option, .. } => {
                bind_option(
                    options.get_or_insert_with(|| sub.options.to_vec()),
                    option,
                    slot,
                );
            }
            HookOwner::Command => {}
        }
    }
    if let Some(options) = options {
        sub.options = Box::leak(options.into_boxed_slice());
    }
}

/// A `state_transitions` block's resolver body bound to `slot`: the
/// descriptor keeps its plain rows and takes the slot's thunk in place of
/// the loader's abstaining placeholder.
fn bind_transition_resolver(
    descriptor: Option<&mut tcl_registry::state_transition::StateTransitionDescriptor>,
    slot: HookSlot,
) {
    if let Some(descriptor) = descriptor {
        descriptor.resolver = pack_hooks::state_transition_resolver_fn(slot);
    }
}

fn bind_option(options: &mut [OptionSpec], name: &str, slot: HookSlot) {
    let Some(hook) = pack_hooks::option_arity_fn(slot) else {
        return;
    };
    for option in options.iter_mut() {
        if option.name != name {
            continue;
        }
        if let OptionValue::Takes(arg) = &mut option.value
            && matches!(arg.arity, OptionArity::Hook(_))
        {
            arg.arity = OptionArity::Hook(hook);
        }
    }
}

// The per-thread host

/// The plan a thread should be serving, and a generation to notice a change
/// by. Generation `0` means "no pack hooks have ever been published", which is
/// the one state [`ensure_thread_host`] answers with a single relaxed load.
static GENERATION: AtomicU64 = AtomicU64::new(0);
struct PublishedPlan {
    plan: Arc<HookPlan>,
    executable:
        std::collections::BTreeMap<String, Arc<dyn tcl_runtime_api::ExecutableArtifactStore>>,
}

static PUBLISHED: Mutex<Option<Arc<PublishedPlan>>> = Mutex::new(None);

thread_local! {
    /// The generation this thread's installed host was built from.
    static INSTALLED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Publish `packs` as the hook plan every worker thread should serve.
///
/// Called where the packs are *loaded* — one workspace has one pack set — and
/// deliberately not where they are queried: publishing only records what to
/// build, since the host itself cannot cross a thread boundary.
///
/// Publishing an empty plan (no pack declares a body, or the packs went away)
/// retires the previous one: threads clear their host on their next
/// [`ensure_thread_host`] and every pack hook abstains again.
pub fn publish(packs: &PackSet) {
    publish_with_executable_sources(packs, None);
}

/// Publish a hook plan with the application's source-scoped bytecode cache.
pub fn publish_with_executable_sources(
    packs: &PackSet,
    sources: Option<&crate::cache::ExecutableSources>,
) {
    let plan = plan_for(packs);
    let executable = sources.map_or_else(std::collections::BTreeMap::new, |sources| {
        packs
            .packs
            .iter()
            .filter_map(|pack| {
                if !hook_bodies_run(pack.provenance())
                    || !plan
                        .packs()
                        .iter()
                        .any(|programs| programs.pack == pack.name)
                {
                    return None;
                }
                let (path, first_hash) = pack.executable_inputs.first()?;
                let (source_digest, merged_inputs) = if pack.executable_inputs.len() == 1 {
                    (*first_hash, &[][..])
                } else {
                    let inputs = pack.executable_inputs.as_slice();
                    let source_digest = crate::cache::merged_source_digest(
                        inputs.iter().map(|(path, hash)| (path.as_path(), *hash)),
                    );
                    (source_digest, inputs)
                };
                let context = format!(
                    "hook sandbox/{:016x}/{:?}/{:?}",
                    packs.key, pack.tier, pack.trust
                );
                let store = sources(crate::cache::ExecutableSource {
                    path,
                    name: &pack.name,
                    vocabulary: &pack.dsl_version,
                    scope: &context,
                    source_digest,
                    merged_inputs,
                })?;
                Some((pack.name.clone(), store))
            })
            .collect()
    });
    let mut published = match PUBLISHED.lock() {
        Ok(published) => published,
        Err(poisoned) => poisoned.into_inner(),
    };
    if plan.is_empty() && published.is_none() {
        // Nothing to serve and nothing to retire: leave the generation at
        // zero so an unaccelerated process never pays for the check.
        return;
    }
    *published = Some(Arc::new(PublishedPlan { plan, executable }));
    GENERATION.fetch_add(1, Ordering::Release);
    // A new plan is new evaluators for every thread that serves it: a memo
    // shared between threads re-keys on the process's evaluator epoch.
    pack_hooks::advance_evaluator_epoch();
    // Teach the registry how to build a thread's host, so any thread that
    // dispatches a hook gets one whether or not its worker closure remembered
    // to call `ensure_thread_host`. Registered here because this is the moment
    // a host becomes worth building at all; idempotent, so repeated reloads
    // cost one `OnceLock` read.
    pack_hooks::set_installer(ensure_thread_host);
}

/// One thread's host for a published plan, built when a hook is first asked
/// for. A server has many worker threads and few of them ever run a hook, so
/// building on install would cost each of them a VM per pack at every publish.
struct PlanHost {
    plan: Arc<PublishedPlan>,
    built: std::cell::OnceCell<Box<dyn PackHookHost>>,
}

impl PlanHost {
    fn host(&self) -> &dyn PackHookHost {
        let built = self.built.get_or_init(|| {
            let host = tclvm_host();
            for programs in self.plan.plan.packs() {
                // Crash containment is the host's default: budgets on,
                // quarantine on first crash, abstention on anything unexpected.
                let _installed = host.install_pack_hooks_cached(
                    programs.clone(),
                    self.plan.executable.get(&programs.pack).cloned(),
                );
            }
            Box::new(host)
        });
        built.as_ref()
    }
}

impl PackHookHost for PlanHost {
    fn invoke(&self, slot: HookSlot, call: &HookCall<'_>) -> HookAnswer {
        self.host().invoke(slot, call)
    }

    fn is_available(&self, slot: HookSlot) -> bool {
        self.host().is_available(slot)
    }
}

/// Give this thread a hook host for the published plan, if it does not have
/// one already.
///
/// Cheap enough for the top of a worker closure: one relaxed atomic load in a
/// process with no pack hooks, one thread-local read once it has them. The
/// build itself, one sandboxed VM per pack, happens when a hook is first
/// called on the thread after a publish ([`PlanHost`]).
pub fn ensure_thread_host() {
    let generation = GENERATION.load(Ordering::Acquire);
    if generation == 0 || INSTALLED.with(std::cell::Cell::get) == generation {
        return;
    }
    let plan = {
        let published = match PUBLISHED.lock() {
            Ok(published) => published,
            Err(poisoned) => poisoned.into_inner(),
        };
        published.clone()
    };
    let Some(plan) = plan else {
        return;
    };
    if plan.plan.is_empty() {
        pack_hooks::clear_host();
    } else {
        // Every worker serving this plan shares one evaluator generation,
        // so their memoised answers are shared too.
        let host = Rc::new(PlanHost {
            plan,
            built: std::cell::OnceCell::new(),
        });
        pack_hooks::install_plan_host(host, generation);
    }
    INSTALLED.with(|installed| installed.set(generation));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::{Origin, PackFile, Tier};
    use std::path::PathBuf;

    const SOURCE: &str = r"
speclib hooked 1 {
    command hooked::strlen {
        arity 1
        arg 0 -role Value
        const_fold -inputs {words} {words ctx} {
            fold [string length [lindex $words 0]]
        }
    }
}
";

    /// Loading a pack writes a compiled-cache entry, and `cache`'s own tests
    /// count the entries under a redirected directory — so every test in this
    /// crate that loads a pack holds the same lock they do.
    fn cache_guard() -> std::sync::MutexGuard<'static, ()> {
        crate::cache::REDIRECT_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn pack_set(name: &str, source: &str) -> PackSet {
        let dir = std::env::temp_dir().join(format!(
            "tcl-spectcl-hooks-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path: PathBuf = dir.join("pack.tclspec");
        std::fs::write(&path, source).expect("write pack");
        crate::pack::load(&[PackFile::new(Tier::Workspace, path, Origin::DotDir, None)])
    }

    /// A reload that changes nothing must not spend a slot: 64 per family is
    /// a compile-time bound, and an editor reloads a pack on every save.
    #[test]
    fn the_same_pack_content_keeps_the_same_slots() {
        let _cache = cache_guard();
        let a = pack_set("same", SOURCE);
        let b = pack_set("same", SOURCE);
        assert_eq!(a.key, b.key, "same path, same bytes, same key");
        let (x, y) = (plan_for(&a), plan_for(&b));
        assert_eq!(x.packs()[0].programs[0].slot, y.packs()[0].programs[0].slot);
        assert!(x.packs()[0].programs[0].slot.is_some());
    }

    /// A worker that never runs a hook must not pay for a VM per pack at every
    /// publish, and one that does must get its answer.
    #[test]
    fn a_plan_host_is_built_by_its_first_call() {
        use tcl_registry::invocation_words::InvocationWordKind;
        use tcl_registry::pack_hooks::HookWord;

        let _cache = cache_guard();
        let plan = plan_for(&pack_set("lazy", SOURCE));
        let slot = plan.packs()[0].programs[0].slot.expect("a slot");
        let host = PlanHost {
            plan: Arc::new(PublishedPlan {
                plan,
                executable: std::collections::BTreeMap::new(),
            }),
            built: std::cell::OnceCell::new(),
        };
        assert!(host.built.get().is_none());
        assert!(host.is_available(slot));
        assert!(host.built.get().is_some());
        let words = [HookWord {
            value: "abcd",
            kind: InvocationWordKind::Literal,
        }];
        let call = HookCall {
            words: &words,
            version: None,
            in_event_body: false,
            option: None,
            constraints: None,
            dialect: None,
            targets: &[],
            budget: tcl_registry::value_transfer::ImplementationBudget::default(),
            depends: &[],
        };
        assert_eq!(host.invoke(slot, &call), HookAnswer::Fold("4".to_owned()));
    }

    #[test]
    fn a_declared_body_replaces_the_abstaining_placeholder() {
        let _cache = cache_guard();
        let packs = pack_set("specialise", SOURCE);
        let plan = plan_for(&packs);
        let command = packs.packs[0]
            .command("hooked::strlen")
            .expect("the pack declares it");
        assert!(
            command.spec.const_fold.is_some(),
            "the loader installs an abstaining placeholder"
        );
        let specialised = specialise(command, &plan);
        assert!(specialised.const_fold.is_some());
        assert!(
            !std::ptr::eq(specialised, command.spec),
            "a specialised spec is a distinct leak, so the loaded one is untouched"
        );
    }

    #[test]
    fn a_pack_with_no_bodies_is_not_respecified() {
        let _cache = cache_guard();
        let packs = pack_set(
            "bodiless",
            "speclib plain 1 {\n  command plain::thing { arity 1 }\n}\n",
        );
        let plan = plan_for(&packs);
        assert!(plan.is_empty());
        let command = packs.packs[0].command("plain::thing").expect("declared");
        assert!(std::ptr::eq(specialise(command, &plan), command.spec));
    }
}
