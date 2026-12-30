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

use tcl_dialect::model::SurfaceQuery;
use tcl_dialect::DialectProfile;
use tcl_registry::{CommandRegistry, CommandSpec};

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

use tcl_registry::model::runtime_context::{
    plain_command, subcommand_gate_profile as gate_profile,
};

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

/// The spec whose subcommands this interpreter's `command` has, and the point
/// they are gated at.
pub(crate) fn gated_command(
    pinned: &'static DialectProfile,
    release: tcl_dialect::TclVersion,
    command: &str,
) -> Option<(&'static CommandSpec, SurfaceQuery<'static>)> {
    let profile = gate_profile(pinned, release);
    plain_command(profile, command).or_else(|| {
        let spec = store_for_profile(profile).get(command)?;
        Some((spec, surface_point(profile)))
    })
}

pub(crate) fn release_subcommands(
    pinned: &'static DialectProfile,
    release: tcl_dialect::TclVersion,
    command: &'static str,
    table: &'static [&'static [u8]],
) -> &'static [&'static [u8]] {
    use tcl_registry::model::runtime_context::ReleaseSubcommandCache;
    static CACHE: ReleaseSubcommandCache<&[u8]> = ReleaseSubcommandCache::new();
    CACHE.available(pinned, release, command, table)
}
