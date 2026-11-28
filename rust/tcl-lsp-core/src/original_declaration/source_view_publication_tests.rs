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

#[test]
fn source_view_transport_keeps_its_exact_session_relationship_purpose() {
    let session = EditorWireSession::allocate().unwrap();
    let locator = OriginalDeclarationHandle {
        schema: 5,
        token: 1,
        session: Some(session),
    };
    let wire = serde_json::to_value(locator).unwrap();
    assert_eq!(wire.as_object().unwrap().len(), 4);
    assert_eq!(
        serde_json::from_value::<OriginalDeclarationHandle>(wire.clone()).unwrap(),
        locator
    );
    let mut changed = wire.clone();
    changed["wirePurpose"] = serde_json::json!("logicalSourceRelationship");
    assert!(serde_json::from_value::<OriginalDeclarationHandle>(changed).is_err());
    let mut changed = wire.clone();
    changed.as_object_mut().unwrap().remove("session");
    assert!(serde_json::from_value::<OriginalDeclarationHandle>(changed).is_err());
    let mut changed = wire.clone();
    changed.as_object_mut().unwrap().remove("wirePurpose");
    assert!(serde_json::from_value::<OriginalDeclarationHandle>(changed).is_err());
    for schema in [1, 2, 3, 4] {
        let mut changed = wire.clone();
        changed["schema"] = serde_json::json!(schema);
        assert!(serde_json::from_value::<OriginalDeclarationHandle>(changed).is_err());
    }
}
