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

//! The C-ABI runtime's dialect ingress — this engine's face of the one
//! shared seam, [`tcl_registry::model::ingress`].
//!
//! The same three helpers `tcl-vm`'s `crate::environment` carries, for the
//! same reason: resolving a dialect *name* with `DialectProfile::by_name`
//! (or, in `codegen_abi`, with a raw `DialectProfile::find`), reaching the
//! registry with `registry_for_profile`, and reading
//! `profile.availability_mask` independently at each availability question
//! would let the two engines drift apart. All three go through the
//! resolved environment instead.
//!
//! Behaviour is unchanged by construction. The only dialect names this
//! runtime accepts are the closed set [`TclVersion::dialect_profile_name`]
//! spells, whose environments are their same-named catalogue entries, so
//! [`profile_for_dialect`] returns the profile `by_name` returned; the
//! generation's command store is the very `Arc` the old `(profile,
//! overlay)` cache owns; and the document authoring mask is test-pinned
//! equal to the threaded profile's `availability_mask` for every profile
//! an ingress can produce.
//!
//! The `&'static DialectProfile` these helpers take and hand back is
//! narrower than the interpreter's own pin, which carries a
//! [`tcl_registry::model::PinnedContext`] instead: [`pin_context`] resolves a
//! [`tcl_runtime_api::RuntimeContext`] through the same ingress, to any
//! environment it knows, and refuses a context it does not agree with.
//!
//! [`TclVersion::dialect_profile_name`]: tcl_dialect::TclVersion::dialect_profile_name

use std::sync::{Mutex, OnceLock};

use tcl_dialect::DialectProfile;
use tcl_dialect::model::SurfaceQuery;
use tcl_registry::CommandRegistry;

/// Resolve a dialect **name** to the profile this interpreter pins.
///
/// The environment-model form of the retired
/// `DialectProfile::by_name(name)`: the resolved environment's
/// [`unit_profile`], which is its same-named catalogue profile for every
/// release name this runtime pins and the permissive fallback for the
/// lenient and unknown spellings.
///
/// [`unit_profile`]: tcl_registry::model::DocumentEnvironment::unit_profile
pub(crate) fn profile_for_dialect(name: &str) -> &'static DialectProfile {
    tcl_registry::model::resolve_environment(name).unit_profile()
}

/// Resolve a [`tcl_runtime_api::RuntimeContext`] through the ingress — the
/// environment-model form of a pin. An overlay nothing has installed is an
/// error here and never the un-overlaid generation under another name.
pub(crate) fn pin_context(
    context: &tcl_runtime_api::RuntimeContext,
) -> Result<tcl_registry::model::PinnedContext, tcl_registry::model::PinError> {
    tcl_registry::model::pin(context)
}

/// The profile every subcommand availability gate answers under: the pinned
/// dialect profile when it is a catalogue profile, which states the surface
/// its environment runs, and otherwise the plain profile of the release the
/// interpreter emulates. The permissive fallback states no surface, and
/// `tk`'s spans the whole release ladder while its core runs 8.6.
///
/// Reading the release name alone answered for a vendor pin with the plain
/// release's table: an iRules interpreter, which emulates 8.4, took `trace
/// add` from `tcl8.4` though the TMM's Tcl has only the three legacy forms.
/// Reading the pinned profile alone answered for a `tk` pin with Tcl 9's
/// `array for`. A pinned profile whose runtime release is not the release
/// the interpreter emulates gates under that release's plain profile, the
/// rule the VM applies to a broadened command surface.
pub(crate) fn gate_profile(
    pinned: &'static DialectProfile,
    release: tcl_dialect::TclVersion,
) -> &'static DialectProfile {
    if pinned.vm_runtime_version == release
        && DialectProfile::find(pinned.name)
            .is_some_and(|catalogued| std::ptr::eq(catalogued, pinned))
    {
        pinned
    } else {
        profile_for_dialect(release.dialect_profile_name())
    }
}

/// The command **store** for `profile` — the resolved environment's
/// registry generation, replacing the retired
/// `tcl_registry::cache::registry_for_profile(profile)`.
///
/// A profile's canonical name **is** a canonical environment id, so this
/// is an id-keyed generation lookup rather than a re-parse, and the
/// generation's store is the same allocation the old per-profile cache
/// published. The `&'static` promotion leaks a clone of one `Arc` per
/// environment, never a second assembly — which is what lets the
/// interpreter keep caching this handle on its pin.
pub(crate) fn store_for_profile(profile: &'static DialectProfile) -> &'static CommandRegistry {
    tcl_registry::model::static_context_for_profile(profile).commands()
}

/// The availability mask a command-surface, subcommand, or option
/// question about `profile` is answered under — its environment's
/// **document authoring mask**, replacing the direct
/// `profile.availability_mask` read.
///
/// Equal to `profile.surface_query()` for every profile an ingress can
/// produce, pinned by `tcl_registry::model::ingress`'s
/// `the_document_mask_is_the_threaded_profiles_mask`.
pub(crate) fn surface_point(profile: &'static DialectProfile) -> SurfaceQuery<'static> {
    tcl_registry::model::static_document_context_for_profile(profile).authoring_query()
}

/// The point a dialect **name** is gated under, `None` when the name is not
/// a declared environment — the fail-closed form.
///
/// The decline arm is kept rather than collapsed onto the lenient fallback
/// [`surface_point`] would give: an intrinsic whose dialect cannot be
/// established must not enter the guarded fast path under the permissive
/// point. The acceptance set is the closed release set
/// [`tcl_dialect::TclVersion::dialect_profile_name`] spells, and the seam's
/// `the_validator_accepts_every_retired_validators_name` pins that nothing
/// the retired name validator accepted is rejected here.
pub(crate) fn known_surface_point_for_dialect(
    name: &str,
) -> Option<tcl_registry::model::AuthoringScope> {
    tcl_registry::model::resolve_known_environment(name)
        .map(|environment| environment.document_authoring_scope())
}

/// One memoised answer: `(command, pinned profile, release, the gate's slice
/// of the engine's table)`.
type SubcommandCacheEntry = (
    &'static str,
    &'static DialectProfile,
    tcl_dialect::TclVersion,
    &'static [&'static [u8]],
);

/// The subset of an engine ensemble `table` the emulated release actually
/// has, in the table's own order, as [`gate_profile`] answers for `pinned`
/// and `release` — the WASM runtime's half of the rule `tcl-vm`'s
/// `environment::release_subcommands` states.
///
/// A `TclMakeEnsemble` table is a *release* fact: `dict getwithdefault`,
/// `string insert` and `chan isbinary` arrive in Tcl 9 while `string
/// bytelength` leaves with it, and resolving against one release's table
/// under every pin both dispatches names the pinned release never had and
/// changes prefix verdicts for names that have nothing to do with them
/// (`dict g` is `get` on 8.6, ambiguous on 9.0; `string in` is `index` on
/// 8.6, ambiguous on 9.0). The names and their gates belong to the registry.
///
/// Only *removal* happens: a name the registry does not model (an engine
/// extra) is kept, so a table stays the engine's own list of what it
/// dispatches and its enumeration order.
///
/// Memoised per `(command, pinned profile, release)` for the same reason the
/// VM's is: resolving the environment by name costs tens of microseconds,
/// which would dominate a `dict get`. The triple is a closed, tiny set and
/// each command name has one table, so the leak is bounded by it.
fn release_subcommand_cache() -> &'static Mutex<Vec<SubcommandCacheEntry>> {
    static CACHE: OnceLock<Mutex<Vec<SubcommandCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

pub(crate) fn release_subcommands(
    pinned: &'static DialectProfile,
    release: tcl_dialect::TclVersion,
    command: &'static str,
    table: &[&'static [u8]],
) -> &'static [&'static [u8]] {
    let cache = release_subcommand_cache();
    let key = |&&(cmd, profile, at, _): &&SubcommandCacheEntry| {
        cmd == command && std::ptr::eq(profile, pinned) && at == release
    };
    if let Some(&(.., hit)) = cache.lock().expect("subcommand cache").iter().find(key) {
        return hit;
    }
    // A vendor store that does not describe the command states no gate for
    // it, so the plain release the engine emulates bounds its table instead
    // of the whole engine table answering (an iRules pin's `info`, `binary`
    // or `package` must not gain Tcl 9's subcommands).
    let gated = gate_profile(pinned, release);
    let (profile, spec) = match store_for_profile(gated).get(command) {
        Some(spec) => (gated, Some(spec)),
        None => {
            let plain = profile_for_dialect(release.dialect_profile_name());
            (plain, store_for_profile(plain).get(command))
        }
    };
    let point = surface_point(profile);
    let filtered: Vec<&'static [u8]> = match spec {
        Some(spec) => table
            .iter()
            .copied()
            .filter(|name| {
                spec.subcommands
                    .iter()
                    .find(|sub| sub.name.as_bytes() == *name)
                    .is_none_or(|sub| {
                        sub.surface.or(spec.surface).is_none_or(|gate| {
                            tcl_dialect::model::surface_admits(gate, Some(&point))
                        })
                    })
            })
            .collect(),
        None => table.to_vec(),
    };
    let leaked: &'static [&'static [u8]] = Vec::leak(filtered);
    cache
        .lock()
        .expect("subcommand cache")
        .push((command, pinned, release, leaked));
    leaked
}
