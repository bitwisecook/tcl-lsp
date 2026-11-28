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

//! Getting a loaded pack into a live registry — at **workspace scope**.
//!
//! This is the one rule in `docs/design/registry/spec-packs.md` that decides whether
//! packs are fast or slow, and it is a rule about *where*, not *how*:
//!
//! > packs layer into the cached registry at workspace scope, **not** the
//! > per-document overlay path stubs use — a pack is parsed per edit of the
//! > pack, never per edit of the code that uses it.
//!
//! So a pack set is installed into the per-profile cached `CommandRegistry`,
//! keyed by the set's content hash, and every query afterwards — hover, role
//! lookup, arity, taint — takes the identical path a compiled-in spec takes:
//! same map, same struct, same field reads. There is no pack-aware code on any
//! hot path, because after this module there is nothing pack-aware left.
//!
//! ## Collision policy
//!
//! **Shipped wins unless the pack says `-override`.** A pack that redeclares
//! `lsort` gets a notice and the shipped `lsort`; a pack that declares
//! `command lsort -override` gets its own. Both outcomes are reported
//! ([`crate::pack::collision_notices`]) — a silent override is exactly as
//! surprising as a silent drop, and the whole point of the policy is that a
//! private pack cannot quietly change what the standard library means.

use std::sync::Arc;

use tcl_dialect::DialectProfile;
use tcl_registry::registry::CommandRegistry;

use crate::hooks;
use crate::loader::PackCommand;
use crate::pack::{MergedPack, PackSet, installs_over};
use tcl_registry::pack_origin::PackOrigin;
use tcl_registry::security_floor::SecurityFloor;
use tcl_registry::spec::CommandSpec;

/// The registry for `profile` with `packs` installed.
///
/// Cached on `(profile, packs.key)`, so the same pack set resolves to the same
/// registry no matter how many times, or from how many threads, it is asked
/// for. No pack set (key `0`) is not a distinct registry — it is the plain
/// profile registry, which keeps "no packs configured" exactly as cheap as it
/// was before packs existed. A set that installs no command (every bundled
/// pack held manifest-only, say) still gets its overlay: every consumer
/// resolves the set by its key, and a key with no overlay behind it is an
/// analysis-context miss.
///
/// Either way the registry carries the compiled-in surface of the core family
/// `profile`'s environment runs on (Jim's own commands for a `jim` profile),
/// with a non-empty set's commands indexed over it
/// ([`tcl_registry::model::profile_store_with_overlay`]).
///
/// Returned as an owning handle. This is the pack-carrying axis, so this is
/// exactly the registry that must be *retirable*: hold the handle for as long
/// as you are reading from it and drop it when you are done, and the
/// generation goes away once a later pack edit has superseded it in the cache
/// (`tcl_registry::cache`'s memory note).
#[must_use]
pub fn registry_with_packs(
    profile: &'static DialectProfile,
    packs: &PackSet,
) -> Arc<CommandRegistry> {
    if packs.key == 0 {
        return std::sync::Arc::clone(
            tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
        );
    }
    // Resolved BEFORE entering the overlay builder: the builder's closure
    // runs with the registry cache's lock held, and resolving a document
    // context takes that same lock to reach the un-overlaid store — doing
    // it inside the closure deadlocks.
    let context = tcl_registry::model::ingress::static_document_context_for_profile(profile);
    tcl_registry::model::profile_store_with_overlay(profile, packs.key, |registry| {
        install_into(registry, packs, context);
    })
}

/// [`registry_with_packs`] by dialect name, resolved the way every other
/// registry lookup in the server resolves one — so an alias or a typo lands on
/// the same entry it always would, now with the workspace's packs on top.
#[must_use]
pub fn registry_for_dialect_with_packs(dialect: &str, packs: &PackSet) -> Arc<CommandRegistry> {
    registry_with_packs(crate::environment::profile_for_dialect(dialect), packs)
}

/// Insert every pack command the collision policy admits.
///
/// Insertion order is pack order then declaration order, and
/// `CommandRegistry::get` answers with the *last* spec registered for a name —
/// which is why an `-override` command replaces the shipped one simply by
/// being inserted, with no removal step.
///
/// Each spec goes in **specialised** ([`hooks::specialise`]): a command that
/// declared a `const_fold { … }` body carries that slot's thunk rather than
/// the loader's abstaining placeholder, so the hook answers as soon as a
/// thread has a host ([`hooks::ensure_thread_host`]) and abstains exactly as
/// before until one does. A pack that declares no body is untouched, and pays
/// nothing.
///
/// # The vendor gate
///
/// A command whose `required_package` names a **closed-world vendor** package
/// this profile does not ship ambient is skipped, exactly as
/// [`ProfileQueries::is_available`] would have hidden it afterwards. Skipping
/// it at insert time is not the same as hiding it at query time, and the
/// difference is why this is here: the bundled tier carries *all six* EDA
/// libraries for *every* dialect (discovery cannot know which shell a document
/// is), four of them declare a `report_timing`, and a registry that took the
/// first one would answer a Vivado document with Cadence's spec — which then
/// fails its own package gate and resolves to nothing at all. Filtering on the
/// way in selects the supplied profile's own ambient library set.
///
/// Hosted packages (`Tk`, tcllib, a private pack's own `package require`) are
/// never affected: they are ambient in no profile, so the gate passes them.
fn install_into(
    registry: &mut CommandRegistry,
    packs: &PackSet,
    context: &tcl_registry::model::ResolvedContext,
) {
    let plan = hooks::plan_for(packs);
    install_into_with_plan(
        registry,
        packs,
        context,
        &plan,
        #[cfg(feature = "programmed-packs")]
        None,
    );
}

fn install_into_with_plan(
    registry: &mut CommandRegistry,
    packs: &PackSet,
    context: &tcl_registry::model::ResolvedContext,
    plan: &hooks::HookPlan,
    #[cfg(feature = "programmed-packs")] mut installed_rows: Option<&mut Vec<InstalledHookOrigin>>,
) {
    for pack in &packs.packs {
        // Ambient-package declarations go in unfiltered: they are a claim
        // about the *runtime* this dialect models, not about a command, so
        // there is no spec for the vendor gate below to weigh them against.
        for ambient in &pack.ambient_packages {
            registry.insert_ambient_package(ambient.name, ambient.version);
        }
        // Special variables likewise: each row carries its own dialect
        // gate, which every reader applies at the query.
        for special in &pack.special_vars {
            registry.insert_special_var(special.spec);
        }
        let provenance = pack.provenance();
        for command in &pack.commands {
            // The gates run where a set is assembled (`pack::load_sources`,
            // and the studio's own set): no codegen-axis stamp reaches a
            // registry from a provenance, or a package, whose gate refuses
            // one, and no declaration from a package whose capability holds
            // neither.
            debug_assert!(
                passed_the_gates(command, provenance),
                "`{}` from a {} pack reached an install past a gate it fails",
                command.spec.name,
                tcl_registry::model::provenance_label(provenance),
            );
            if context.required_package_available(command.spec.required_package)
                && installs_over(command, registry)
            {
                let specialised = hooks::specialise(command, plan);
                // Invariant I6. An override replaces the shipped spec
                // wholesale, so without this a four-line workspace pack could
                // strip `exec`'s TAINT_SINK and silence taint diagnostics
                // about the repository that shipped the pack. The floor is not
                // keyed on the tier: see `security_floor`'s module docs.
                let installed = if let Some(shipped) = registry.get(specialised.name) {
                    let mut merged = specialised.clone();
                    SecurityFloor::of(shipped).apply(&mut merged);
                    keep_shipped_compilers(&mut merged, shipped);
                    merged
                } else {
                    let mut added = specialised.clone();
                    added.native_compilation = added
                        .native_compilation
                        .or_else(|| added_command_compiler(&added, registry));
                    added
                };
                let installed: &'static CommandSpec = Box::leak(Box::new(installed));
                registry.insert_static(installed);
                // Which pack it came from: a site specialised on it stamps
                // these facts, and a VM admits the site only while it holds
                // the same ones (`PackSet::fact_stamps`).
                let origin = pack_origin(pack, command);
                #[cfg(feature = "programmed-packs")]
                if let Some(rows) = installed_rows.as_mut() {
                    rows.push(InstalledHookOrigin {
                        original: command.spec,
                        installed,
                        file: command.file.clone(),
                        pack: pack.name.clone(),
                        provenance,
                        origin: origin.clone(),
                    });
                }
                registry.insert_pack_origin(installed, origin);
                // The body a `-package-source` backing named, as the load read
                // it: the compiler has no file to go to.
                if let Some(text) = &command.reference_text {
                    registry.insert_reference_text(installed, std::sync::Arc::clone(text));
                }
            }
        }
    }
}

/// Registry and source allocations produced together by the actual installer.
/// This retains provenance only; it grants no Native execution permission.
#[cfg(feature = "programmed-packs")]
pub(crate) struct OwnedHookRegistry {
    registry: Arc<CommandRegistry>,
    plan: Arc<hooks::HookPlan>,
    profile: &'static DialectProfile,
    installed: Vec<InstalledHookOrigin>,
}

#[cfg(feature = "programmed-packs")]
struct InstalledHookOrigin {
    original: &'static CommandSpec,
    installed: &'static CommandSpec,
    file: std::path::PathBuf,
    pack: String,
    provenance: tcl_dialect::model::Provenance,
    origin: PackOrigin,
}

#[cfg(feature = "programmed-packs")]
impl OwnedHookRegistry {
    pub(crate) fn registry(&self) -> &Arc<CommandRegistry> {
        &self.registry
    }

    pub(crate) fn plan(&self) -> &Arc<hooks::HookPlan> {
        &self.plan
    }

    pub(crate) fn profile(&self) -> &'static DialectProfile {
        self.profile
    }

    /// Whether this installer published `selected`.
    pub(crate) fn installs(&self, selected: &CommandSpec) -> bool {
        self.installed
            .iter()
            .any(|row| std::ptr::eq(selected, row.installed))
    }

    pub(crate) fn owns_binding(
        &self,
        selected: &CommandSpec,
        original: &CommandSpec,
        file: &std::path::Path,
        pack: &str,
    ) -> bool {
        self.installed
            .iter()
            .filter(|row| {
                std::ptr::eq(selected, row.installed)
                    && std::ptr::eq(original, row.original)
                    && row.file == file
                    && row.pack == pack
                    && hooks::hook_bodies_run(row.provenance)
                    && self.registry.pack_origin(selected) == Some(&row.origin)
            })
            .count()
            == 1
    }
}

/// Build a private reader and capture the exact allocations the installer
/// publishes. The shared overlay cache cannot substitute a same-content load.
#[cfg(feature = "programmed-packs")]
pub(crate) fn owned_hook_registry(
    profile: &'static DialectProfile,
    packs: &PackSet,
) -> OwnedHookRegistry {
    let context = tcl_registry::model::ingress::static_document_context_for_profile(profile);
    let plan = hooks::plan_for(packs);
    let mut installed = Vec::new();
    let registry =
        tcl_registry::model::private_profile_store_with_overlay(profile, packs.key, |registry| {
            install_into_with_plan(registry, packs, context, &plan, Some(&mut installed));
        });
    OwnedHookRegistry {
        registry,
        plan,
        profile,
        installed,
    }
}

/// Distinct private stores one process may build. Each build leaks its
/// installed specs once, so stores are kept by pack key and the count is
/// capped rather than evicted: eviction would not reclaim them.
///
/// Measured 2026-10-28 on `x86_64`: a store leaks one `CommandSpec` of 1824
/// bytes per installed pack command (the two-command fixture leaks 3648),
/// plus a copied subcommand slice only where shipped compilers are
/// re-attached; the store itself is `Arc`-owned and freed. The cap bounds
/// the leak at 64 × 1824 bytes ≈ 114 KiB per installed pack command.
#[cfg(feature = "programmed-packs")]
const MAX_OWNED_HOOK_REGISTRIES: usize = 64;

/// Private stores by profile and pack key, built at most once each.
#[cfg(feature = "programmed-packs")]
pub(crate) struct OwnedHookRegistryMemo {
    entries: std::sync::Mutex<Vec<(&'static str, u64, Arc<OwnedHookRegistry>)>>,
    cap: usize,
}

#[cfg(feature = "programmed-packs")]
impl OwnedHookRegistryMemo {
    pub(crate) const fn new(cap: usize) -> Self {
        Self {
            entries: std::sync::Mutex::new(Vec::new()),
            cap,
        }
    }

    /// The store for `packs` under `profile`, built on first request.
    /// `None` once the cap is reached for a store not yet built.
    pub(crate) fn get(
        &self,
        profile: &'static DialectProfile,
        packs: &PackSet,
    ) -> Option<Arc<OwnedHookRegistry>> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, _, held)) = entries
            .iter()
            .find(|(name, key, _)| *name == profile.name && *key == packs.key)
        {
            return Some(Arc::clone(held));
        }
        if entries.len() >= self.cap {
            return None;
        }
        let built = Arc::new(owned_hook_registry(profile, packs));
        entries.push((profile.name, packs.key, Arc::clone(&built)));
        Some(built)
    }
}

#[cfg(feature = "programmed-packs")]
static OWNED_HOOK_REGISTRIES: OwnedHookRegistryMemo =
    OwnedHookRegistryMemo::new(MAX_OWNED_HOOK_REGISTRIES);

/// The process's bounded private store for `packs` under `profile`.
#[cfg(feature = "programmed-packs")]
pub(crate) fn bounded_owned_hook_registry(
    profile: &'static DialectProfile,
    packs: &PackSet,
) -> Option<Arc<OwnedHookRegistry>> {
    OWNED_HOOK_REGISTRIES.get(profile, packs)
}

/// An `-override` describes the shipped command itself: the interpreter's
/// command, and so the compile procedure C registered for it and each of
/// its subcommands, is unchanged by a pack's description of it. A pack never
/// authors a native compiler (the loader refuses that contract); the shipped
/// one is kept wherever the override has none.
fn keep_shipped_compilers(merged: &mut CommandSpec, shipped: &CommandSpec) {
    merged.native_compilation = merged.native_compilation.or(shipped.native_compilation);
    let shipped_compiler = |name: &str| {
        shipped
            .subcommands
            .iter()
            .find(|sub| sub.name == name)
            .and_then(|sub| sub.native_compilation)
    };
    if merged
        .subcommands
        .iter()
        .any(|sub| sub.native_compilation.is_none() && shipped_compiler(sub.name).is_some())
    {
        let subcommands: Vec<_> = merged
            .subcommands
            .iter()
            .map(|sub| {
                let mut sub = sub.clone();
                sub.native_compilation = sub.native_compilation.or(shipped_compiler(sub.name));
                sub
            })
            .collect();
        merged.subcommands = Box::leak(subcommands.into_boxed_slice());
    }
}

/// The compile procedure a fresh interpreter holds for a command a pack adds.
/// A command an extension or a `proc` creates has none (`Tcl_CreateObjCommand`
/// registers no `compileProc`), so it compiles as a generic invocation. An
/// `alias_of` carrying an admitted bundled codegen stamp is specialised as its
/// target (the VM checks the alias hop), so it takes the target's compiler
/// from the registry it is installed into; without the stamp it is an alias
/// command, which no compile procedure compiles either.
fn added_command_compiler(
    added: &CommandSpec,
    registry: &CommandRegistry,
) -> Option<tcl_registry::native_compilation::NativeCompilationSpec> {
    if let Some(target) = added.alias_of
        && crate::stamps::carries_stamp(added)
    {
        return registry
            .get(target)
            .and_then(|target| target.native_compilation);
    }
    Some(tcl_registry::native_compilation::NativeCompilationSpec {
        grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
        operation: tcl_registry::SemanticOperationId::Invoke,
        body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
    })
}

/// Whether `command` left the load as its gates would have it: a codegen-axis
/// stamp only from a provenance and a package that admit one, and `alias_of`
/// or a `runtime_backing` only from a tier whose capability holds them.
/// [`install_into`] asserts it.
fn passed_the_gates(command: &PackCommand, provenance: tcl_dialect::model::Provenance) -> bool {
    (crate::stamps::stamps_admitted(provenance, command.dependency_tier)
        || !crate::stamps::carries_stamp(command.spec))
        && crate::stamps::declaration_refusals(command.spec, command.dependency_tier).is_empty()
}

/// The origin `command` of `pack` installs with — the pack's name, the
/// content hash of the source that declared it, and the vocabulary it was
/// read under. [`PackSet::fact_stamps`] builds a VM's held facts from the
/// same answer, so a site's stamp and the facts held for its pack set agree
/// by construction.
pub(crate) fn pack_origin(pack: &MergedPack, command: &PackCommand) -> PackOrigin {
    PackOrigin {
        pack: pack.name.clone(),
        content_hash: command.content_hash,
        vocabulary_version: crate::VOCABULARY_VERSION.to_owned(),
        provenance: pack.provenance(),
    }
}
