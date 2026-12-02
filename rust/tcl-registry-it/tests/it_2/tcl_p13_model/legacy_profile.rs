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

//! Profile-side oracles for parity with the context queries.

use tcl_dialect::DialectProfile;
use tcl_dialect::model::{Family, SpecProvider, SpecSurface, surface_admits};
use tcl_registry::hover::OptionSpec;
use tcl_registry::model::context::core_tcl_floor;
use tcl_registry::spec::{CommandSpec, SubCommand, SubSubCommand};
use tcl_registry::{CommandRegistry, Traits, VendorSurface};

pub(super) trait ProfileOracle {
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
}

fn package_available(profile: &DialectProfile, required: Option<&'static str>) -> bool {
    match required {
        None => true,
        Some(pkg) => {
            !tcl_registry::model::surface::is_closed_world_package(pkg)
                || profile.is_ambient_package(pkg)
        }
    }
}

impl ProfileOracle for DialectProfile {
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
}

pub(super) trait LegacyProfileOracle {
    /// Whether `sub` (of `spec`) is available under this profile: the
    /// subcommand's own dialect gate — falling back to the parent command's —
    /// intersected with the availability point (§5.1).
    fn is_subcommand_available(&self, spec: &CommandSpec, sub: &SubCommand) -> bool;

    /// Whether `sub_sub` (a second-level operation of `sub`, itself a
    /// subcommand of `spec`) is available under this profile at the resolved
    /// `package_version`.
    ///
    /// Both axes apply, exactly as they do one level up: the dialect gate
    /// `sub_sub.surface` inherits from `sub.surface.or(spec.surface)` and is
    /// intersected with the availability point, and the owning package's
    /// [`crate::lifecycle::Lifecycle`] must admit `package_version` (`None` =
    /// permissive).
    fn is_sub_subcommand_available(
        &self,
        spec: &CommandSpec,
        sub: &SubCommand,
        sub_sub: &SubSubCommand,
        package_version: Option<&str>,
    ) -> bool;

    /// Option / switch names of subcommand `sub`, whose options inherit
    /// `sub.surface.or(spec.surface)` as their parent gate.
    fn available_sub_option_names(&self, spec: &CommandSpec, sub: &SubCommand)
    -> Vec<&'static str>;

    /// The profile's **own vendor command surface**, summarised from
    /// registry data (§5.4 "out-of-registry vendor knowledge"): the
    /// available commands carrying this profile's vendor bit, grouped by
    /// `NS::` namespace prefix (bare names group under `""`), sorted by
    /// descending size then name. `None` for profiles with no vendor
    /// surface of their own. Feeds generated consumers (the AI prompt's
    /// F5-surface summary) so prose can never drift from the data.
    fn vendor_surface(&self, registry: &CommandRegistry) -> Option<VendorSurface>;

    /// The **declared version range** of `spec` on this profile's keyed
    /// library axis, when `spec` belongs to one of the profile's ambient
    /// `Keyed` pins (the F5 surfaces): the explicit introduction release,
    /// or the axis **baseline** (BIG-IP 15.0 — "the data is declared
    /// against 15.0+") when none is recorded, plus the removal release
    /// (`None` = still present). `None` for specs outside a keyed pin —
    /// their plain `min_version` semantics are untouched.
    fn keyed_version_range(
        &self,
        spec: &CommandSpec,
    ) -> Option<(Option<&'static str>, Option<&'static str>)>;

    /// The ambient `Keyed` [`tcl_dialect::LibraryPin`] `spec` belongs to
    /// under this profile: by its `owning_package`, or — for a
    /// **vendor-own** spec (its gate carries the profile's vendor bit and
    /// no plain-Tcl version, the same membership rule
    /// [`ProfileQueries::vendor_surface`] uses) — the profile's single
    /// ambient keyed pin, so the F5 packs need no per-spec
    /// `required_package` backfill to sit on the version axis.
    fn keyed_pin_for(&self, spec: &CommandSpec) -> Option<&'static tcl_dialect::LibraryPin>;
}

impl LegacyProfileOracle for DialectProfile {
    fn is_subcommand_available(&self, spec: &CommandSpec, sub: &SubCommand) -> bool {
        sub.surface
            .or(spec.surface)
            .is_none_or(|gate| surface_admits(gate, Some(&self.surface_query())))
    }

    fn is_sub_subcommand_available(
        &self,
        spec: &CommandSpec,
        sub: &SubCommand,
        sub_sub: &SubSubCommand,
        package_version: Option<&str>,
    ) -> bool {
        sub_sub
            .surface
            .or(sub.surface)
            .or(spec.surface)
            .is_none_or(|gate| surface_admits(gate, Some(&self.surface_query())))
            && sub_sub.available_for_version(package_version)
    }

    fn available_sub_option_names(
        &self,
        spec: &CommandSpec,
        sub: &SubCommand,
    ) -> Vec<&'static str> {
        let parent = sub.surface.or(spec.surface);
        let mut names: Vec<&'static str> = Vec::new();
        for opt in sub.options {
            if self.is_option_available(opt, parent) && !names.contains(&opt.name) {
                names.push(opt.name);
            }
        }
        names
    }

    fn vendor_surface(&self, registry: &CommandRegistry) -> Option<VendorSurface> {
        let vendor = self.vendor_surface?;
        let mut by_ns: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        let mut command_count = 0usize;
        for name in registry.command_names() {
            let Some(spec) = self.resolve_command(registry, name) else {
                continue;
            };
            // Vendor-OWN means the vendor provider identifies it: a surface
            // that also names the plain Tcl versions is shared library data
            // (tcllib's "everywhere but the closed sandboxes" rows), not the
            // vendor's own.
            if !spec.surface.is_some_and(|rows| {
                rows.iter().any(|row| row.provider == vendor)
                    && !rows
                        .iter()
                        .any(|row| row.provider == SpecProvider::Core(Family::Tcl))
            }) {
                continue;
            }
            command_count += 1;
            let (holder, _) = tcl_syntax::naming::key_holder_and_tail(name);
            let namespaces = tcl_syntax::naming::key_segments(holder);
            let namespace = namespaces.first().map_or("", String::as_str);
            *by_ns.entry(namespace.to_owned()).or_insert(0) += 1;
        }
        if command_count == 0 {
            return None;
        }
        let mut namespaces: Vec<(String, usize)> = by_ns.into_iter().collect();
        namespaces.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Some(VendorSurface {
            command_count,
            namespaces,
        })
    }
    fn keyed_version_range(
        &self,
        spec: &CommandSpec,
    ) -> Option<(Option<&'static str>, Option<&'static str>)> {
        let pin = self.keyed_pin_for(spec)?;
        let tcl_dialect::LibraryVersion::Keyed(key) = pin.version else {
            return None;
        };
        let lifecycle = spec.lifecycle.with_baseline(key.baseline_version());
        Some((lifecycle.introduced, lifecycle.retired))
    }

    fn keyed_pin_for(&self, spec: &CommandSpec) -> Option<&'static tcl_dialect::LibraryPin> {
        let keyed_ambient = |pin: &&'static tcl_dialect::LibraryPin| {
            pin.ambient && matches!(pin.version, tcl_dialect::LibraryVersion::Keyed(_))
        };
        if let Some(pkg) = spec.owning_package()
            && let Some(pin) = self.library_pin(pkg)
        {
            return keyed_ambient(&pin).then_some(pin);
        }
        let vendor = self.vendor_surface?;
        let vendor_own = spec.surface.is_some_and(|rows| {
            rows.iter().any(|row| row.provider == vendor)
                && !rows
                    .iter()
                    .any(|row| row.provider == SpecProvider::Core(Family::Tcl))
        });
        if !vendor_own {
            return None;
        }
        self.libraries.iter().find(keyed_ambient)
    }
}
