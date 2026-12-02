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
fn field_keys_are_unique_and_documented() {
    for list in [COMMAND_FIELDS, SUBCOMMAND_FIELDS] {
        let mut seen: Vec<&str> = Vec::new();
        for field in list {
            assert!(!seen.contains(&field.key), "duplicate field {}", field.key);
            assert!(!field.label.is_empty(), "{} has no label", field.key);
            assert!(!field.doc.is_empty(), "{} has no help text", field.key);
            assert!(
                GROUPS.contains(&field.group),
                "{} is in unknown group {}",
                field.key,
                field.group
            );
            seen.push(field.key);
        }
    }
}

#[test]
fn every_named_catalogue_exists() {
    let cats = super::catalogue_values(json!([]));
    let cats = cats.as_object().expect("catalogues is an object");
    for list in [COMMAND_FIELDS, SUBCOMMAND_FIELDS] {
        for field in list {
            if let FieldKind::Enum { catalogue, .. }
            | FieldKind::FlagSet { catalogue, .. }
            | FieldKind::EnumList { catalogue } = field.kind
            {
                assert!(
                    cats.contains_key(catalogue),
                    "{} names missing catalogue {catalogue}",
                    field.key
                );
            }
        }
    }
}
