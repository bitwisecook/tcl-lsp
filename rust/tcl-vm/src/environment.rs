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

//! The VM's dialect ingress — this engine's face of the one shared seam,
//! [`tcl_registry::model::ingress`].
//!
//! Every dialect **name** the VM accepts as a release (there is exactly one
//! kind: the release name a [`TclVersion`] pin spells,
//! [`Vm::set_runtime_version`]) resolves here, once, through
//! [`tcl_registry::model::resolve_environment`], and every registry access and
//! availability point the engine reads is derived from the resolved
//! environment rather than from a second lookup of the string. A
//! [`RuntimeContext`] ([`Vm::pin_context`]) resolves through the same ingress
//! to any environment it knows ([`pin_context`]).
//!
//! The release-name helpers change nothing the VM admits. The names they
//! resolve are the closed set [`TclVersion::dialect_name`] spells, whose
//! environments are their same-named catalogue entries, so [`profile_for_dialect`] returns
//! the same profile `DialectProfile::by_name` returns; the generation's
//! command store is the same `Arc` the per-profile cache owns, so
//! [`store_for_profile`] returns the allocation `registry_for_profile`
//! returns; and the document authoring mask is test-pinned to the threaded
//! profile's `surface_query` for every profile an ingress can produce, so
//! [`surface_point`] answers the command-availability gate exactly as the mask
//! read does.
//!
//! **Scope: the VM executes Tcl 9 semantics.** The closed set above is a
//! set of *Tcl releases*; a dialect with no Tcl ladder rung (`jim`) never
//! reaches [`Vm::set_runtime_version`] — its projected profile
//! (`DialectProfile::projected_from_point`) carries
//! `vm_runtime_version = V9_0`, so a Jim unit is *compiled* under Jim's
//! grammar and *executed* as Tcl 9. That is the intended boundary today.
//! The eventual, recorded in `docs/design/registry/dialect-profile-model.md` §2.5,
//! is a pin that is a `tcl_dialect::DialectPoint` rather than a
//! `TclVersion`, at which point this module resolves it the same way and
//! nothing upstream changes: every consumer here already derives from the
//! resolved environment, never from the name.
//!
//! [`RuntimeContext`]: tcl_runtime_api::RuntimeContext
//! [`Vm::pin_context`]: crate::Vm::pin_context
//! [`Vm::set_runtime_version`]: crate::Vm::set_runtime_version
//! [`TclVersion`]: tcl_dialect::TclVersion
//! [`TclVersion::dialect_name`]: tcl_dialect::TclVersion::dialect_name

use std::sync::{Mutex, OnceLock};

use tcl_dialect::model::SurfaceQuery;
use tcl_dialect::model::surface_admits;
use tcl_dialect::{DialectProfile, TclVersion};
use tcl_registry::CommandRegistry;
use tcl_registry::model::{PinError, PinnedContext};
use tcl_runtime_api::RuntimeContext;

/// Resolve a dialect **name** to the profile this VM pins.
///
/// The environment-model form of the name resolver: the resolved
/// environment's [`unit_profile`], which is its same-named catalogue
/// profile for every release name the VM pins and the permissive fallback
/// for the lenient and unknown spellings — exactly `by_name`'s answer at
/// every one of this engine's ingresses.
///
/// [`unit_profile`]: tcl_registry::model::DocumentEnvironment::unit_profile
pub(crate) fn profile_for_dialect(name: &str) -> &'static DialectProfile {
    tcl_registry::model::resolve_environment(name).unit_profile()
}

/// Resolve a [`RuntimeContext`] through the ingress — the environment-model
/// form of a pin. An overlay nothing has installed is an error here and never
/// the un-overlaid generation under another name.
pub(crate) fn pin_context(context: &RuntimeContext) -> Result<PinnedContext, PinError> {
    tcl_registry::model::pin(context)
}

/// The command **store** for `profile` — the resolved environment's
/// registry generation, from
/// `tcl_registry::model::static_context_for_profile(profile).commands()`.
///
/// A profile's canonical name **is** a canonical environment id, so this
/// is an id-keyed generation lookup rather than a re-parse, and the
/// generation's store is the same allocation
/// `tcl_registry::model::assembly`'s `command_store` publishes.
///
/// The `&'static` promotion is sound because the un-overlaid generation
/// axis is a closed set and those entries are retained unconditionally,
/// so the promotion leaks a clone of one `Arc`, never a second assembly.
/// That matters here — the VM caches this handle on the pin and consults
/// it on every command resolution.
pub(crate) fn store_for_profile(profile: &'static DialectProfile) -> &'static CommandRegistry {
    tcl_registry::model::static_context_for_profile(profile).commands()
}

/// The point the builtin command-surface gate answers at for `profile` —
/// the **document authoring point** of the profile's environment, rather
/// than a direct `profile.surface_query()` read.
///
/// Equal to `profile.surface_query()` for every profile an ingress can
/// produce, pinned by `tcl_registry::model::ingress`'s
/// `the_document_point_matches_the_threaded_profile`.
pub(crate) fn surface_point(profile: &'static DialectProfile) -> SurfaceQuery<'static> {
    tcl_registry::model::static_document_context_for_profile(profile).authoring_query()
}

/// The profile every subcommand availability gate answers under: the profile
/// the VM exposes commands under — the pinned dialect profile, unless a host
/// broadened the surface — when it is a catalogue profile, which states the
/// surface its environment runs, and otherwise the plain profile of the release
/// the VM emulates. The permissive fallback states no surface, and `tk`'s spans
/// the whole release ladder while its core runs 8.6.
///
/// Reading the release name alone answered for a vendor pin with the plain
/// release's table: an iRules VM, which emulates 8.4, took `trace add` from
/// `tcl8.4` though the TMM's Tcl has only the three legacy forms. Reading the
/// surface alone answered for a `tk` pin with Tcl 9's `array for`.
///
/// A host broadening (`Vm::set_command_surface_profile`) chooses which
/// commands resolve, not which subcommands the emulated release's ensembles
/// have: a surface whose runtime release is not the VM's (`tcl9.0` over an
/// 8.4 pin) gates under the plain emulated release, as runtime/rust, which
/// has no broadening, always does.
pub(crate) fn gate_profile(
    surface: &'static DialectProfile,
    release: TclVersion,
) -> &'static DialectProfile {
    if surface.vm_runtime_version == release
        && DialectProfile::find(surface.name)
            .is_some_and(|catalogued| std::ptr::eq(catalogued, surface))
    {
        surface
    } else {
        profile_for_dialect(release.dialect_profile_name())
    }
}

/// One memoised answer: `(command, surface, release, the gate's slice of the
/// engine's table)`.
type SubcommandCacheEntry = (
    &'static str,
    &'static DialectProfile,
    TclVersion,
    &'static [&'static str],
);

/// The subset of an engine ensemble `table` the emulated release actually
/// has, in the table's own order, as [`gate_profile`] answers for `surface`
/// and `release`.
///
/// A `TclMakeEnsemble` table is a *release* fact: `dict getwithdefault`,
/// `array for`, `file tempdir` and `info cmdtype` arrive in Tcl 9, and a
/// handler that resolves against one release's table under every pin gets
/// two things wrong at once — it dispatches a subcommand the pinned release
/// never had, and, worse, a 9-only name silently changes an 8.x prefix
/// verdict for a name that has nothing to do with it (`dict g` is `get` on
/// 8.6 and ambiguous on 9.0). The names and their gates belong to the
/// registry, so this filters the engine's table through the selected
/// release's surface rather than duplicating the release facts here.
///
/// Only *removal* happens: a name the registry does not model (an engine
/// extra) is kept, so a table stays the engine's own list of what it
/// dispatches and its enumeration order.
///
/// This sits on the dispatch path of the hottest ensembles (`dict`, `string`,
/// `info`), and resolving the environment by name costs tens of microseconds
/// — 6x the whole cost of a `dict get` — so the answer is memoised per
/// `(command, surface, release)`. That triple is a closed, tiny set, and each
/// engine has exactly one table per command name, so the leak is bounded by it.
fn release_subcommand_cache() -> &'static Mutex<Vec<SubcommandCacheEntry>> {
    static CACHE: OnceLock<Mutex<Vec<SubcommandCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

pub(crate) fn release_subcommands(
    surface: &'static DialectProfile,
    release: TclVersion,
    command: &'static str,
    table: &[&'static str],
) -> &'static [&'static str] {
    let cache = release_subcommand_cache();
    let key = |&&(cmd, profile, at, _): &&SubcommandCacheEntry| {
        cmd == command && std::ptr::eq(profile, surface) && at == release
    };
    if let Some(&(.., hit)) = cache.lock().expect("subcommand cache").iter().find(key) {
        return hit;
    }
    // A vendor store that does not describe the command states no gate for
    // it, so the plain release the engine emulates bounds its table instead
    // of the whole engine table answering (an iRules pin's `info`, `binary`
    // or `package` must not gain Tcl 9's subcommands).
    let gated = gate_profile(surface, release);
    let (profile, spec) = match store_for_profile(gated).get(command) {
        Some(spec) => (gated, Some(spec)),
        None => {
            let plain = profile_for_dialect(release.dialect_profile_name());
            (plain, store_for_profile(plain).get(command))
        }
    };
    let point = surface_point(profile);
    let filtered: Vec<&'static str> = match spec {
        Some(spec) => table
            .iter()
            .copied()
            .filter(|name| {
                spec.subcommands
                    .iter()
                    .find(|sub| sub.name == *name)
                    .is_none_or(|sub| {
                        sub.surface
                            .or(spec.surface)
                            .is_none_or(|gate| surface_admits(gate, Some(&point)))
                    })
            })
            .collect(),
        None => table.to_vec(),
    };
    let leaked: &'static [&'static str] = Vec::leak(filtered);
    cache
        .lock()
        .expect("subcommand cache")
        .push((command, surface, release, leaked));
    leaked
}
