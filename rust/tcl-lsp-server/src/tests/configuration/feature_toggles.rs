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

//! Folder feature-toggle resolution.

use super::*;

/// The dedicated `tclLsp.xcDiagnostics.enabled` setting controls XC diagnostics
/// for the folder. Omitting it inherits the global setting.
#[tokio::test]
async fn folder_config_maps_xc_diagnostics_section_to_toggle() {
    let backend = test_backend();
    let folder = Uri::from_str("file:///project").unwrap();
    let uri = Uri::from_str("file:///project/app.tcl").unwrap();

    let enabled = parse_folder_config(&serde_json::json!({
        "xcDiagnostics": { "enabled": true },
    }))
    .expect("folder config");
    backend
        .apply_folder_configs(vec![(folder.clone(), enabled)])
        .await;
    assert!(
        backend.xc_diagnostics_enabled(&uri).await,
        "tclLsp.xcDiagnostics.enabled must set the xcDiagnostics toggle",
    );

    let empty = parse_folder_config(&serde_json::json!({})).expect("folder config");
    backend
        .apply_folder_configs(vec![(folder.clone(), empty)])
        .await;
    assert!(!backend.xc_diagnostics_enabled(&uri).await);

    backend
        .apply_global_config(&serde_json::json!({ "xcDiagnostics": { "enabled": true } }))
        .await
        .unwrap();
    assert!(
        backend.xc_diagnostics_enabled(&uri).await,
        "the absent folder setting must inherit a global opt-in",
    );

    let disabled = parse_folder_config(&serde_json::json!({
        "xcDiagnostics": { "enabled": false },
    }))
    .expect("folder config");
    backend.apply_folder_configs(vec![(folder, disabled)]).await;
    assert!(
        !backend.xc_diagnostics_enabled(&uri).await,
        "an explicit folder opt-out must override a global opt-in",
    );
}
