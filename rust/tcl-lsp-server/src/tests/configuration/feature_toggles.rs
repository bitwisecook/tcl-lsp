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

//! Folder feature-toggle invariants.

use super::*;

/// The folder-over-global overlay `getEffectiveConfig` and
/// every provider gate share.  A folder that mentions one feature must
/// override exactly that one and leave the rest of the global set alone —
/// the mistake in the other direction (a folder resetting unmentioned keys
/// to their defaults) would silently re-enable a globally-disabled feature
/// for every document under that folder.
#[test]
fn folder_toggles_overlay_only_the_keys_the_folder_sets() {
    let mut global = FeatureToggles::default();
    global.apply(
        serde_json::json!({ "hover": false, "completion": false })
            .as_object()
            .unwrap(),
    );
    let mut folder = FeatureToggles::default();
    folder.apply(
        serde_json::json!({ "hover": true, "selectionRange": false })
            .as_object()
            .unwrap(),
    );

    let merged = global.overlaid_with(&folder);
    assert!(merged.is_enabled("hover"), "folder must win over global");
    assert!(
        !merged.is_enabled("completion"),
        "a key the folder does not mention keeps the global value"
    );
    assert!(
        !merged.is_enabled("selectionRange"),
        "a key only the folder sets must take effect"
    );
    assert!(
        merged.is_enabled("definition"),
        "a key neither sets keeps its default"
    );
    // Default-off keys stay off through the overlay unless something sets
    // them, so an opt-in feature cannot be switched on by mere merging.
    assert!(!merged.is_enabled("inlayTypeHints"));
    assert!(!merged.is_enabled_default_off("willSaveWaitUntil"));

    // An empty folder override is the identity, which is what makes the
    // no-folder-config case indistinguishable from the pre-overlay
    // behaviour.
    let unchanged = global.overlaid_with(&FeatureToggles::default());
    assert_eq!(unchanged.resolved_map(), global.resolved_map());
}

/// The shipped `tclLsp.xcDiagnostics.enabled` setting is a dedicated
/// config *section*, not a `features.*` key — `parse_folder_config` must
/// still map it onto the `xcDiagnostics` feature toggle so the advertised
/// `VS Code` opt-in actually reaches `xc_diagnostics_enabled`.
#[test]
fn folder_config_maps_xc_diagnostics_section_to_toggle() {
    let cfg = serde_json::json!({ "xcDiagnostics": { "enabled": true } });
    let fc = parse_folder_config(&cfg).expect("folder config");
    assert_eq!(
        fc.feature_toggles.set.get("xcDiagnostics").copied(),
        Some(true),
        "tclLsp.xcDiagnostics.enabled must set the xcDiagnostics toggle",
    );
    assert!(fc.feature_toggles.is_enabled_default_off("xcDiagnostics"));

    // Absent section leaves the (default-off) toggle unset.
    let empty = parse_folder_config(&serde_json::json!({})).expect("folder config");
    assert_eq!(empty.feature_toggles.set.get("xcDiagnostics"), None);
    assert!(
        !empty
            .feature_toggles
            .is_enabled_default_off("xcDiagnostics")
    );
}
