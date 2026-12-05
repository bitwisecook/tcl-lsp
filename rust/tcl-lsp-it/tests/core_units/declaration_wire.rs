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

use tcl_ide_nav::declaration_registry::OriginalDeclarationHandle;

#[test]
fn session_wire_bytes_are_lossless_and_legacy_shapes_stay_strict() {
    let nonce = serde_json::json!(vec![255; 16]);
    for schema in [3, 4] {
        let value = serde_json::json!({
            "schema": schema, "token": 1, "session": nonce,
            "wirePurpose": "logicalSourceRelationship",
        });
        let handle: OriginalDeclarationHandle = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(handle).unwrap(), value);
    }
    for schema in [1, 2] {
        let legacy = serde_json::json!({"schema":schema,"token":1});
        let handle: OriginalDeclarationHandle = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(serde_json::to_value(handle).unwrap(), legacy);
        for session in [nonce.clone(), serde_json::Value::Null] {
            assert!(
                serde_json::from_value::<OriginalDeclarationHandle>(
                    serde_json::json!({"schema":schema,"token":1,"session":session})
                )
                .is_err()
            );
        }
    }
    for session in [
        serde_json::json!([0]),
        serde_json::json!(vec![256; 16]),
        serde_json::Value::Null,
    ] {
        assert!(
            serde_json::from_value::<OriginalDeclarationHandle>(serde_json::json!({
                "schema": 3, "token": 1, "session": session,
                "wirePurpose": "logicalSourceRelationship",
            }))
            .is_err()
        );
    }
}

#[test]
fn source_view_transport_keeps_its_exact_session_relationship_purpose() {
    let wire = serde_json::json!({
        "schema": 5, "token": 1, "session": vec![42; 16],
        "wirePurpose": "originalSourceViewRelationship",
    });
    let locator: OriginalDeclarationHandle = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(locator).unwrap(), wire);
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
