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

use super::*;
use std::future::Future;
use tcl_dialect::model::WorkspaceTrust;

#[tokio::test]
async fn original_folder_and_trust_setters_wait_for_the_report_input_owner() {
    let backend = crate::tests::test_backend();
    let folder: Uri = "file:///pack-configuration-source".parse().unwrap();
    let params = InitializeParams {
        workspace_folders: Some(vec![tower_lsp_server::ls_types::WorkspaceFolder {
            uri: folder.clone(),
            name: "pack".to_owned(),
        }]),
        ..InitializeParams::default()
    };
    let inputs = backend.session.database.analyser_inputs_gate.read().await;
    let mut folders = Box::pin(backend.apply_workspace_folders(&params));
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(folders.as_mut().poll(&mut context).is_pending());
    assert!(
        backend
            .session
            .workspace
            .workspace_folders
            .lock()
            .await
            .is_empty()
    );
    drop(inputs);
    folders.await;
    assert_eq!(
        *backend.session.workspace.workspace_folders.lock().await,
        vec![folder]
    );
    let params = InitializeParams {
        initialization_options: Some(serde_json::json!({"workspaceTrust": "untrusted"})),
        ..InitializeParams::default()
    };
    let inputs = backend.session.database.analyser_inputs_gate.read().await;
    let mut trust = Box::pin(backend.apply_initialization_options(&params));
    assert!(trust.as_mut().poll(&mut context).is_pending());
    assert_eq!(
        *backend.workspace_trust.lock().await,
        WorkspaceTrust::Trusted
    );
    drop(inputs);
    trust.await;
    assert_eq!(
        *backend.workspace_trust.lock().await,
        WorkspaceTrust::Untrusted
    );
}
