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

//! The MCP server's dialect ingress — its face of the one shared seam,
//! [`tcl_registry::model::ingress`].
//!
//! Every dialect **name** an MCP tool accepts — a tool call's `dialect`
//! argument, the process-wide session dialect `set_dialect` holds, a
//! detector verdict, the fixed `f5-irules` the iRule tools simulate —
//! resolves here, once, and the availability questions a tool then asks
//! are answered by the resolved environment's [`ResolvedContext`] rather
//! than by `ProfileQueries` over a threaded profile.
//!
//! Nothing here changes a tool's answer. The catalogue names the tools resolve
//! map to their same-named environments, whose `unit_profile` is the same
//! profile `DialectProfile::by_name` returns for that name, and whose
//! document context answers under the **document authoring mask** —
//! test-pinned equal to the threaded profile's `surface_query` for every
//! profile an ingress can produce.

use tcl_dialect::DialectProfile;
use tcl_registry::model::ResolvedContext;

/// Resolve a dialect **name** to the profile a tool threads — the
/// environment-model form of `DialectProfile::by_name` and of the named
/// constructors (`plain_tcl`, `irules`, `tk`).
pub fn profile_for_dialect(name: &str) -> &'static DialectProfile {
    tcl_registry::model::resolve_environment(name).unit_profile()
}

/// Resolve a dialect **name** only when it names a real environment — the
/// validator form, mirroring `DialectProfile::find` / `resolve_known` at
/// the two MCP ingresses that must reject an unknown spelling rather than
/// serve the lenient fallback: `set_dialect` and `tk_layout`.
pub fn known_profile_for_dialect(name: &str) -> Option<&'static DialectProfile> {
    tcl_registry::model::resolve_known_environment(name)
        .map(|environment| environment.unit_profile())
}

/// The canonical environment id `name` resolves to, as a `&'static str`,
/// or `None` when it names no environment.
///
/// The `&'static` comes from the promoted document context, which the
/// generation cache retains for the process by design — the same promotion
/// [`context_for_dialect`] relies on. It gives the session-dialect plumbing a
/// `&'static` spelling, and folds aliases to the canonical id on the way (the
/// session already holds a canonical id).
pub fn canonical_id_for_dialect(name: &str) -> Option<&'static str> {
    tcl_registry::model::is_known_environment_name(name)
        .then(|| context_for_dialect(name).environment.id.as_str())
}

/// The **document context** a dialect name's answers are given under — the
/// assistance view that replaces the whole `ProfileQueries` surface:
/// command resolution, availability, options, keyed version ranges.
pub fn context_for_dialect(name: &str) -> &'static ResolvedContext {
    tcl_registry::model::static_document_context_for(name)
}

/// The availability point the **analyser** ingress gives a dialect name —
/// resolved through the seam rather than read back off a registry generation's
/// profile *stamp*.
///
/// Deliberately not the document authoring point: it sinks `tk` to the
/// permissive fallback's point instead of adding the `Tk` package, which
/// is what the collision check in [`crate::spectcl`] has always compared
/// under.
pub fn analyser_point_for_dialect(name: &str) -> tcl_dialect::model::SurfaceQuery<'static> {
    tcl_registry::model::resolve_environment(name)
        .analyser_profile()
        .surface_query()
}

/// The command **store** for a dialect name — the resolved environment's
/// registry generation, replacing `tcl_registry::registry_for_dialect` and
/// `registry_for_profile` at the sites that want the plain catalogue store
/// rather than the pack-layered one.
pub fn store_for_dialect(name: &str) -> &'static tcl_registry::CommandRegistry {
    tcl_registry::model::static_context_for(name).commands()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_ids_fold_aliases_and_reject_unknown_names() {
        crate::install_surfaces();
        assert_eq!(canonical_id_for_dialect("irules"), Some("f5-irules"));
        assert_eq!(canonical_id_for_dialect("tcl9.0"), Some("tcl9.0"));
        assert_eq!(canonical_id_for_dialect("klingon"), None);
        assert_eq!(canonical_id_for_dialect(""), None);
        // Every canonical catalogue name is its own id.
        for profile in DialectProfile::all() {
            assert_eq!(canonical_id_for_dialect(profile.name), Some(profile.name));
        }
    }

    /// The document context a verb answers under asks the same surface
    /// questions the threaded profile does, for every name this ingress can
    /// produce.
    ///
    /// Not structural equality: the context resolves the F5 trunk to its
    /// measured build (`8.4.6`) where the profile names the ladder line
    /// (`8.4`), and no shipped surface tells those apart.
    #[test]
    fn the_document_context_answers_like_the_threaded_profile() {
        crate::install_surfaces();
        let names: Vec<&str> = DialectProfile::all()
            .iter()
            .map(|profile| profile.name)
            .chain(["tk", "tcl", "", "irules", "klingon"])
            .collect();
        for name in names {
            assert!(
                tcl_registry::model::surface::points_answer_alike(
                    &context_for_dialect(name).authoring_query(),
                    &profile_for_dialect(name).surface_query(),
                ),
                "{name}"
            );
        }
    }
}
