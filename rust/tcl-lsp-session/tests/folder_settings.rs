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

//! Public folder settings and feature composition contracts.

use tcl_lsp_session::folder_settings::{FolderGenericPatterns, IlxPluginSpec, parse_folder_config};
use tcl_session::feature_toggles::FeatureToggles;

#[test]
fn folder_config_parses_entry_points() {
    let cfg = serde_json::json!({
        "entryPoints": ["main.tcl", "src/app.tcl"],
    });
    let fc = parse_folder_config(&cfg).unwrap();
    assert_eq!(
        fc.entry_points,
        Some(vec!["main.tcl".to_owned(), "src/app.tcl".to_owned()])
    );
}

#[test]
fn folder_config_parses_the_iruleslx_plugin_mapping() {
    let fc = parse_folder_config(&serde_json::json!({
        "iruleslx": {
            "plugins": { "prod": "workspaces/ws_alpha", "other": "/abs/ws" },
            "rules": { "prod": ["irules/http", "irules/tcp"] },
        }
    }))
    .expect("folder config");
    // Sorted by plugin name: a JSON object has no guaranteed order, and an
    // unstable candidate list would make an ambiguity report unstable too.
    assert_eq!(
        fc.iruleslx,
        vec![
            IlxPluginSpec {
                plugin: "other".to_owned(),
                workspace: "/abs/ws".to_owned(),
                extra_rule_dirs: Vec::new(),
            },
            IlxPluginSpec {
                plugin: "prod".to_owned(),
                workspace: "workspaces/ws_alpha".to_owned(),
                extra_rule_dirs: vec!["irules/http".to_owned(), "irules/tcp".to_owned()],
            },
        ]
    );
}

#[test]
fn an_iruleslx_rules_entry_without_a_plugin_entry_is_dropped() {
    // Extra caller directories are only meaningful once the plugin's own
    // workspace is known. Keeping the half-declaration would widen the
    // search for a plugin that still resolves by the directory-name
    // convention — an association the user never made.
    let fc = parse_folder_config(&serde_json::json!({
        "iruleslx": { "rules": { "prod": ["irules"] } }
    }))
    .expect("folder config");
    assert_eq!(fc.iruleslx, [] as [IlxPluginSpec; 0]);
    // …and an empty workspace path is not a declaration either.
    let blank = parse_folder_config(&serde_json::json!({
        "iruleslx": { "plugins": { "prod": "  " } }
    }))
    .expect("folder config");
    assert_eq!(blank.iruleslx, [] as [IlxPluginSpec; 0]);
}

/// The folder-scoped `tclLsp.dialect` must survive the parse.  Without a
/// `FolderConfig` dialect field to land in, the scoped
/// `workspace/configuration` reply's value is silently dropped and every
/// folder uses the session default.
#[test]
fn parse_folder_config_reads_and_validates_the_dialect() {
    let fc =
        parse_folder_config(&serde_json::json!({ "dialect": "f5-irules" })).expect("folder config");
    assert_eq!(fc.dialect.as_deref(), Some("f5-irules"));
    // A config-only profile (not a `SpecSurface`-parseable Tcl dialect) is
    // accepted, matching what `initializationOptions.folderDialects` takes.
    let bigip =
        parse_folder_config(&serde_json::json!({ "dialect": "f5-bigip" })).expect("folder cfg");
    assert_eq!(bigip.dialect.as_deref(), Some("f5-bigip"));
    // An unknown name is dropped rather than pinning the folder to a
    // dialect no provider can resolve.
    let bogus =
        parse_folder_config(&serde_json::json!({ "dialect": "klingon" })).expect("folder cfg");
    assert_eq!(bogus.dialect, None);
    // An absent key inherits the session default.
    let absent =
        parse_folder_config(&serde_json::json!({ "extraCommands": [] })).expect("folder cfg");
    assert_eq!(absent.dialect, None);
}

#[test]
fn parse_folder_config_reads_extra_library_and_generic_patterns() {
    let cfg = serde_json::json!({
        "extraCommands": ["mylib::send", "mylib::recv"],
        "signatureHelp": { "disabledCommands": [" ::::set ", "incr", "set"] },
        "libraryPaths": ["/proj/lib"],
        "diagnostics": { "genericVariablePatterns": ["^proj_"] },
    });
    let fc = parse_folder_config(&cfg).expect("folder config");
    assert_eq!(
        fc.extra_commands.as_deref(),
        Some(["mylib::send".to_owned(), "mylib::recv".to_owned()].as_slice()),
    );
    assert_eq!(
        fc.library_paths.as_deref(),
        Some(["/proj/lib".to_owned()].as_slice())
    );
    assert_eq!(
        fc.signature_help_disabled_commands.as_deref(),
        Some(["::incr".to_owned(), "::set".to_owned()].as_slice()),
        "command names use the shared Tcl qualified-name canonicalisation",
    );
    assert_eq!(
        fc.generic_variable_patterns,
        FolderGenericPatterns::Replace(vec!["^proj_".to_owned()]),
    );
}

/// An explicit `genericVariablePatterns: null` selects the analyser's
/// built-in defaults (`BuiltinDefaults`), distinct from an absent key
/// (`Inherit`) and from a present array (`Replace`). Pins the third state.
#[test]
fn parse_folder_config_generic_patterns_null_is_builtin_defaults() {
    let with_null = serde_json::json!({
        "diagnostics": { "genericVariablePatterns": null },
    });
    let fc = parse_folder_config(&with_null).expect("folder config");
    assert_eq!(
        fc.generic_variable_patterns,
        FolderGenericPatterns::BuiltinDefaults,
        "null requests the built-in defaults",
    );

    // Negative: an absent key leaves the default `Inherit` (no override).
    let absent = serde_json::json!({ "extraCommands": ["x"] });
    let fc_absent = parse_folder_config(&absent).expect("folder config");
    assert_eq!(
        fc_absent.generic_variable_patterns,
        FolderGenericPatterns::Inherit,
        "an absent key inherits the global value",
    );
}

/// Scoped XC diagnostics settings support inheritance and an explicit opt-out.
#[test]
fn folder_config_maps_xc_diagnostics_section_to_toggle() {
    let enabled = parse_folder_config(&serde_json::json!({
        "xcDiagnostics": { "enabled": true },
    }))
    .expect("folder config");
    let empty = parse_folder_config(&serde_json::json!({})).expect("folder config");
    let disabled = parse_folder_config(&serde_json::json!({
        "xcDiagnostics": { "enabled": false },
    }))
    .expect("folder config");
    let mut global = FeatureToggles::default();
    assert!(
        global
            .overlaid_with(&enabled.feature_toggles)
            .is_enabled_default_off("xcDiagnostics"),
        "tclLsp.xcDiagnostics.enabled must set the xcDiagnostics toggle",
    );
    assert!(
        !global
            .overlaid_with(&empty.feature_toggles)
            .is_enabled_default_off("xcDiagnostics"),
    );

    global.set_flag("xcDiagnostics", true);
    assert!(
        global
            .overlaid_with(&empty.feature_toggles)
            .is_enabled_default_off("xcDiagnostics"),
        "the absent folder setting must inherit a global opt-in",
    );
    assert!(
        !global
            .overlaid_with(&disabled.feature_toggles)
            .is_enabled_default_off("xcDiagnostics"),
        "an explicit folder opt-out must override a global opt-in",
    );
}
