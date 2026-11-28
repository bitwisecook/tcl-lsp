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
fn session_wire_bytes_are_lossless_and_legacy_shapes_stay_strict() {
    let nonce: EditorWireSession =
        serde_json::from_value(serde_json::json!(vec![255; 16])).unwrap();
    for schema in [3, 4] {
        let handle = OriginalDeclarationHandle {
            schema,
            token: 1,
            session: Some(nonce),
        };
        let value = serde_json::to_value(handle).unwrap();
        assert_eq!(value["session"], serde_json::json!(vec![255; 16]));
        assert_eq!(
            serde_json::from_value::<OriginalDeclarationHandle>(value).unwrap(),
            handle
        );
    }
    for schema in [1, 2] {
        let legacy = serde_json::json!({"schema":schema,"token":1});
        let handle: OriginalDeclarationHandle = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(serde_json::to_value(handle).unwrap(), legacy);
        for session in [serde_json::json!(nonce), serde_json::Value::Null] {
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
            serde_json::from_value::<OriginalDeclarationHandle>(
                serde_json::json!({"schema":3,"token":1,"session":session})
            )
            .is_err()
        );
    }
}
