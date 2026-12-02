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

//! Profile-aware availability queries over registry data.
//!
//! [`DialectProfile`] lives in the foundational `tcl-dialect` crate, below
//! this one, so it cannot know about [`CommandSpec`] / [`CommandRegistry`].
//! This extension trait gives the profile its availability API (design doc
//! §5.1) at the registry layer: **every** availability consumer resolves
//! commands through these methods, so the mask query and the profile-level
//! operator-head exclusion (§9) are applied uniformly. iRules availability is
//! fully explicit in each spec's surface, so a sandbox-banned command such as
//! `exec` simply never carries an iRules row; there is no subtractive disable
//! list left to bypass.

use tcl_dialect::DialectProfile;

use crate::hover::OptionSpec;
use crate::model::context::core_tcl_floor;
use crate::registry::CommandRegistry;
use crate::spec::CommandSpec;
use crate::traits::Traits;
use tcl_dialect::model::{SpecSurface, surface_admits};

/// Availability queries a resolved [`DialectProfile`] answers against
/// registry data (design doc §5.1/§5.2). Implemented for `DialectProfile`
/// here because the spec types live above the foundational crate.
pub trait ProfileQueries {
    /// Whether `spec` is available under this profile: does the spec's
    /// surface admit [`DialectProfile::surface_query`], and — for a profile
    /// whose math operators are not command heads (`f5-irules`) — the
    /// [`Traits::OPERATOR_COMMAND`] exclusion. iRules availability is fully
    /// explicit in each spec's surface (an iRules row is present iff iRules
    /// enables it), so there is no subtractive ban list.
    ///
    /// This is the same trio [`CommandRegistry::spec_visible`] enforces
    /// inside profile-stamped registries; it lives here too so profile-side
    /// queries agree with point queries on any registry.
    fn is_available(&self, spec: &CommandSpec) -> bool;

    /// Resolve `name` to its command spec under this profile — the single
    /// availability primitive the diagnostics (W123/W002), completion,
    /// and the CLI snapshot share. Point query + disable filter.
    fn resolve_command<'r>(
        &self,
        registry: &'r CommandRegistry,
        name: &str,
    ) -> Option<&'r CommandSpec>;

    /// Whether `opt` is available under this profile, given the gate it
    /// inherits from its parent (`spec.surface`, or
    /// `sub.surface.or(spec.surface)` for a subcommand option).
    ///
    /// This is the §5.2 option-gating semantics — a genuine change from
    /// the old `contains` rule:
    ///
    /// - **membership** — the gate must admit the profile's point, so an
    ///   option inherited from a vendor command resolves under that
    ///   vendor's composed profile (the old `contains` silently dropped
    ///   every inherited option on every vendor command), and
    /// - **upper bound** — the gate's [`core_tcl_floor`] must not
    ///   exceed [`DialectProfile::version_ceiling`], so a tcl9.0-only
    ///   option cannot leak into an 8.5-superset profile whose point its
    ///   gate happens to admit.
    ///
    /// A gate of `None` on both the option and its parent means "no
    /// restriction".
    fn is_option_available(
        &self,
        opt: &OptionSpec,
        parent_gate: Option<&'static [SpecSurface]>,
    ) -> bool;

    /// Declared option / switch names of `spec` available under this
    /// profile, in declaration order with duplicates removed — the
    /// profile-aware `switch_names` (§5.1's `available_options`).
    fn available_option_names(&self, spec: &CommandSpec) -> Vec<&'static str>;

    /// The [`OptionSpec`]s of `spec` available under this profile, in
    /// declaration order. (`'static`: spec option tables are interned.)
    fn available_option_specs(&self, spec: &CommandSpec) -> Vec<&'static OptionSpec>;
}

/// A profile's vendor command surface summary (see
/// [`ProfileQueries::vendor_surface`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorSurface {
    /// Total vendor-tagged commands available under the profile.
    pub command_count: usize,
    /// `(namespace_prefix, command_count)` per `NS::` prefix, sorted by
    /// descending count then name; bare (un-namespaced) commands group
    /// under an empty prefix.
    pub namespaces: Vec<(String, usize)>,
}

/// Whether `required` is satisfied under `profile` — the profile-side face
/// of the one closed-world rule, `ResolvedContext::required_package_available`.
///
/// - `None` — no package gate, always satisfied.
/// - a **hosted** library (Tk, tcllib, the stdlib packages): satisfied. The
///   command stays known; a missing `package require` is reported by W120,
///   not by hiding the command.
/// - a **closed-world** package — one some environment ships as part of its
///   own runtime and no environment hosts for installation: satisfied only
///   when *this* profile ships it ambient, so a `vivado` command never
///   resolves under a plain-Tcl or rival-vendor profile.
///
/// The classification comes from
/// [`is_closed_world_package`](crate::model::surface::is_closed_world_package),
/// the same predicate `ResolvedContext` reads, so a profile and a resolved
/// context cannot disagree about which packages are closed-world. What a
/// profile *cannot* answer is the `AmbientPlusRequire` policy: that needs a
/// document's `package require`s, which is a context fact, not a profile one.
fn package_available(profile: &DialectProfile, required: Option<&'static str>) -> bool {
    match required {
        None => true,
        Some(pkg) => {
            !crate::model::surface::is_closed_world_package(pkg) || profile.is_ambient_package(pkg)
        }
    }
}

impl ProfileQueries for DialectProfile {
    fn is_available(&self, spec: &CommandSpec) -> bool {
        spec.supports_dialect(Some(self.surface_query()))
            && (self.operators_as_commands || !spec.traits.contains(Traits::OPERATOR_COMMAND))
            && package_available(self, spec.required_package)
    }

    fn resolve_command<'r>(
        &self,
        registry: &'r CommandRegistry,
        name: &str,
    ) -> Option<&'r CommandSpec> {
        registry
            .get_for_surface(name, Some(self.surface_query()))
            .filter(|spec| self.is_available(spec))
    }

    fn is_option_available(
        &self,
        opt: &OptionSpec,
        parent_gate: Option<&'static [SpecSurface]>,
    ) -> bool {
        let Some(gate) = opt.surface.or(parent_gate) else {
            // No restriction on the option or its parent.
            return true;
        };
        if !surface_admits(gate, Some(&self.surface_query())) {
            return false;
        }
        match (core_tcl_floor(gate), self.version_ceiling) {
            (Some(min), Some(ceiling)) => min <= ceiling,
            // A pure vendor gate has no version floor; a profile without a
            // ceiling accepts every version.
            _ => true,
        }
    }

    fn available_option_names(&self, spec: &CommandSpec) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = Vec::new();
        let mut consider = |opt: &OptionSpec| {
            if self.is_option_available(opt, spec.surface) && !names.contains(&opt.name) {
                names.push(opt.name);
            }
        };
        for opt in spec.options {
            consider(opt);
        }
        for form in spec.command_forms {
            for opt in form.options {
                consider(opt);
            }
        }
        names
    }

    fn available_option_specs(&self, spec: &CommandSpec) -> Vec<&'static OptionSpec> {
        let mut out: Vec<&'static OptionSpec> = Vec::new();
        let mut consider = |opt: &'static OptionSpec| {
            if self.is_option_available(opt, spec.surface)
                && !out.iter().any(|o| o.name == opt.name)
            {
                out.push(opt);
            }
        };
        for opt in spec.options {
            consider(opt);
        }
        for form in spec.command_forms {
            for opt in form.options {
                consider(opt);
            }
        }
        out
    }
}
