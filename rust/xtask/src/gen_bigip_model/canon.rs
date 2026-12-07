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

//! Canonical JSON projection shared by the generated BIG-IP model structs.

use std::fmt::Write as _;

use anyhow::{Context, Result};

use super::ModelField;

pub(super) const HEADER: &str = "// @generated — do not edit.\n\
    //! Generated `Canon` (canonical JSON) impls for the model structs.\n\n\
    // Generated file: glob re-exports and long per-struct impls are inherent to\n\
    // codegen and not hand-fixable without editing the generator.\n\
    #![allow(clippy::wildcard_imports, clippy::too_many_lines)]\n\n\
    use super::*;\n";

fn expression(field: &ModelField) -> Option<String> {
    let member = format!("self.{}", field.name);
    Some(match field.ty {
        "String" => format!("serde_json::Value::String({member}.clone())"),
        "i64" | "bool" => format!("serde_json::json!({member})"),
        "Option<crate::range::Range>" => format!("crate::canonical::opt_range({member})"),
        "Vec<String>" => format!("crate::canonical::vec_str(&{member})"),
        "std::collections::HashMap<String, (usize, usize)>" => {
            format!("crate::canonical::field_offsets(&{member})")
        }
        "crate::value::BigipList" => format!("crate::canonical::list(&{member})"),
        "Option<crate::value::Address>"
        | "Option<crate::value::Destination>"
        | "Option<crate::value::FQDN>"
        | "Option<crate::value::IPAddress>"
        | "Option<crate::value::Network>" => {
            format!("crate::canonical::opt_scalar({member}.as_ref())")
        }
        "crate::model::ProfileType" | "crate::model::DataGroupType" => {
            format!(r#"serde_json::json!({{"e": {member}.py_name()}})"#)
        }
        ty if ty.starts_with("Vec<Bigip") || ty == "Vec<crate::value::FirewallRule>" => {
            format!("crate::canonical::vec_tagged(&{member})")
        }
        _ => return None,
    })
}

pub(super) fn write_record(output: &mut String, record: &str, fields: &[ModelField]) -> Result<()> {
    let _ = writeln!(
        output,
        "\nimpl crate::canonical::Canon for {record} {{\n    fn canon_type(&self) -> &'static str {{ \"{record}\" }}"
    );
    output.push_str(
        "    fn canon_fields(&self) -> serde_json::Value {\n        let mut o = serde_json::Map::new();\n",
    );
    for field in fields {
        let value = expression(field).with_context(|| {
            format!(
                "no canonical JSON encoding for {record}.{} of type {}",
                field.name, field.ty
            )
        })?;
        let _ = writeln!(
            output,
            "        o.insert(\"{}\".to_owned(), {value});",
            field.name
        );
    }
    output.push_str("        serde_json::Value::Object(o)\n    }\n}\n");
    Ok(())
}
