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

//! Scalar parser projection of the historical BIG-IP model.

use std::fmt::Write as _;

use super::ModelField;

pub(super) const HEADER: &str = r"// @generated — do not edit.
//! Generated scalar per-kind parsers.

// Generated file: uniform by-value parser signatures, `x = y.clone()` assigns,
// and glob re-exports are emitted by codegen and not hand-fixable without
// editing the generator.
#![allow(clippy::needless_pass_by_value)]
#![allow(clippy::assigning_clones)]
#![allow(clippy::wildcard_imports)]
#![allow(unused_variables)]

use super::*;
";

pub(super) fn function_name(record: &str) -> String {
    let mut name = String::from("parse_");
    for (index, ch) in record.chars().enumerate() {
        if index != 0 && ch.is_ascii_uppercase() {
            name.push('_');
        }
        name.push(ch.to_ascii_lowercase());
    }
    name
}

fn assignment(field: &ModelField) -> Option<String> {
    let function = match (field.name.as_str(), field.ty) {
        ("name", _) => return Some("crate::parser::scalar::name_leaf(full_path)".to_owned()),
        ("full_path", _) => return Some("full_path.to_owned()".to_owned()),
        ("range", _) => return Some("Some(range)".to_owned()),
        ("description", "String") => {
            return Some("crate::parser::scalar::description(&props)".to_owned());
        }
        ("state", "String") => return Some("crate::parser::scalar::state_flag(&props)".to_owned()),
        ("module", _) => return None,
        (_, "String") => "get_str",
        (_, "i64") => "get_int",
        (_, "bool") => "get_bool",
        (_, "Vec<String>") => "list_field",
        _ => return None,
    };
    // Historical scalar parsers derive their keys from the model spelling.
    let key = field.name.trim_end_matches('_').replace('_', "-");
    Some(format!(
        "crate::parser::scalar::{function}(&props, {key:?})"
    ))
}

pub(super) fn write_record(output: &mut String, record: &str, fields: &[ModelField]) {
    let function = function_name(record);
    let _ = writeln!(
        output,
        "\n/// Scalar parser for `{record}` (generated). Structured fields stay\n\
        /// at their `Default`; faithful for scalar-only kinds.\n\
        #[must_use]\n\
        pub fn {function}(full_path: &str, body: &str, range: crate::range::Range) -> {record} {{"
    );
    let _ = writeln!(
        output,
        "    let props = crate::parser::scalar::props_map(body);\n    let mut obj = {record}::default();\n    let _ = &props;"
    );
    let mut assigned = false;
    for field in fields {
        if let Some(value) = assignment(field) {
            let _ = writeln!(output, "    obj.{} = {value};", field.name);
            assigned = true;
        }
    }
    if !assigned {
        output.push_str("    let _ = (full_path, range);\n");
    }
    output.push_str("    obj\n}\n");
}
