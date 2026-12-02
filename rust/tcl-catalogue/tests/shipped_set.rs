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

//! The shipped set as a whole: the environments assembled from it, and the
//! cross-editor static source display its surfaces' rows support.

use std::sync::Arc;

use tcl_dialect::model::EnvironmentRegistry;
use tcl_registry::model::{ContextRegistry, KeyedVersions, registry_for_environment};

fn install() {
    tcl_catalogue::install().expect("the shipped surface set installs");
}

fn new_registry_for(profile_name: &str) -> Arc<ContextRegistry> {
    let environments = EnvironmentRegistry::compiled();
    let definition = environments.resolve(profile_name).expect(profile_name);
    let identity = environments.identity_of(&definition);
    registry_for_environment(&definition, &identity, &KeyedVersions::default())
}

/// The new-model-only environments behave sensibly even though no old
/// profile pins them, and the placement model decides the whole Tk
/// surface at the generation boundary: the `tk` environment ships Tk
/// **ambient** (`wish`), every plain-Tcl environment **hosts** it
/// (visible under the open world, W120 nagging), and a **closed**
/// world assembles none of it.
#[test]
fn the_tk_environment_hosts_tk_without_a_vendor_bit() {
    install();
    let tk = new_registry_for("tk");
    assert!(tk.resolve_command("button").is_some());
    assert!(tk.resolve_command("lmap").is_some(), "core rides along");
    assert!(tk.context().placement_is_ambient("Tk"));
    // Hosted, and still resolvable: §5.3's lenient open world.
    for hosted in ["tcl", "tcl8.6", "tcl9.0"] {
        let generation = new_registry_for(hosted);
        assert!(generation.resolve_command("button").is_some(), "{hosted}");
        assert!(!generation.context().placement_is_ambient("Tk"), "{hosted}");
        assert!(generation.context().can_host_package("Tk"), "{hosted}");
    }
    // Closed worlds assemble no Tk at all — `package require` is not
    // part of any of these languages, so the surface was never
    // callable there (the one enumerated delta; see
    // `old_available_after_p3`).
    for closed in ["f5-irules", "bpf", "spectcl"] {
        let generation = new_registry_for(closed);
        for name in ["button", "wm", "pack", "ttk::treeview"] {
            assert!(
                generation.resolve_command(name).is_none(),
                "`{name}` under `{closed}`"
            );
        }
        assert!(!generation.context().can_host_package("Tk"), "{closed}");
    }
    // …and the closure is exactly Tk-shaped: the core surface and the
    // environment's own words are untouched.
    let spectcl = new_registry_for("spectcl");
    assert!(spectcl.resolve_command("lmap").is_some());
    assert!(spectcl.resolve_command("option").is_some(), "spectcl word");
}

#[test]
fn static_display_extends_real_regex_option_rows_without_reordering_existing_union() {
    install();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let before = tcl_registry::source_navigation::static_tcl_source_display(&registry)
        .expect("authored source display");
    // The union follows the regex commands' order, and `regsub` (the
    // last) brings its own `-command` row (Tcl 9.0), so a row is added to
    // `regsub` for the extension to land after the whole existing union.
    registry.insert(tcl_registry::CommandSpec {
        name: "regsub",
        pattern_type: Some(tcl_registry::PatternType::Regex),
        options: &[tcl_registry::hover::OptionSpec {
            name: "-sourcefuture",
            ..tcl_registry::hover::OptionSpec::DEFAULT
        }],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let after = tcl_registry::source_navigation::static_tcl_source_display(&registry).unwrap();
    assert_eq!(
        &after.regex_options[..before.regex_options.len()],
        &before.regex_options
    );
    assert_eq!(after.regex_options.last(), Some(&"-sourcefuture"));
    registry.insert(tcl_registry::CommandSpec {
        name: "unrelated_source_pattern",
        pattern_type: Some(tcl_registry::PatternType::Regex),
        options: &[tcl_registry::hover::OptionSpec {
            name: "-foreignsource",
            ..tcl_registry::hover::OptionSpec::DEFAULT
        }],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    assert_eq!(
        tcl_registry::source_navigation::static_tcl_source_display(&registry),
        Some(after)
    );
}

/// The shipped default build carries every row the static display recipe
/// checks (Tcl's `oo::objdefine` among the class definers, itcl's class).
#[test]
fn the_shipped_default_build_supports_the_static_display() {
    install();
    assert!(
        tcl_registry::source_navigation::static_tcl_source_display(
            &tcl_registry::CommandRegistry::build_default()
        )
        .is_some()
    );
}
