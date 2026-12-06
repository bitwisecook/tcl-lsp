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

//! Project the BIG-IP schema onto the historical typed Rust model.

mod pem;

use std::fmt::Write as _;
use std::fs;
use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use tcl_bigip_schema::{BigipRegistry, ValueKind, default_registry};

use crate::util::{repo_root, write_if_changed};

const OUTPUT: &str = "rust/tcl-bigip/src/model/gen/pem.rs";
const HEADER: &str = "// @generated — do not edit.\n\
    //! Generated BIG-IP `pem` model structs.\n\n\
    // Generated BIG-IP config records are flat data structs of\n\
    // independent, orthogonal boolean attributes (mirroring the tmsh\n\
    // object schema) — not state machines, so struct_excessive_bools is\n\
    // a false positive here and is allowed deliberately.\n\
    #![allow(clippy::struct_excessive_bools)]\n\
    #![allow(unused_imports)]\n\n\
    use super::*;\n";

struct Record {
    kind: &'static str,
    name: Option<&'static str>,
    fields: &'static [Field],
}

#[derive(Clone, Copy)]
enum Field {
    Property(&'static [&'static str]),
    ModelText(&'static str),
}

fn type_name(kind: &str) -> String {
    let mut name = String::from("Bigip");
    for word in kind.split('_') {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            name.push(first.to_ascii_uppercase());
            name.push_str(chars.as_str());
        }
    }
    name
}

fn write_field(output: &mut String, name: &str, ty: &str) {
    let _ = writeln!(output, "    /// `{name}`\n    pub {name}: {ty},");
}

fn render(registry: &BigipRegistry) -> Result<String> {
    let mut output = String::from(HEADER);
    let mut previous = String::new();
    for record in pem::RECORDS {
        let object = registry
            .get(record.kind)
            .with_context(|| format!("missing PEM model kind {:?}", record.kind))?;
        let [("pem", header)] = object.header_types else {
            anyhow::bail!("expected one PEM header for {:?}", record.kind);
        };
        let name = record
            .name
            .map_or_else(|| type_name(object.kind()), str::to_owned);
        ensure!(
            name > previous,
            "PEM model record names must be unique and sorted"
        );
        let _ = writeln!(
            output,
            "\n/// `{name}`.\n#[derive(Debug, Clone, PartialEq, Default)]\npub struct {name} {{"
        );
        previous = name;
        write_field(&mut output, "name", "String");
        write_field(&mut output, "full_path", "String");
        for &field in record.fields {
            match field {
                Field::ModelText(name) => write_field(&mut output, name, "String"),
                Field::Property(path) => {
                    let property = registry.property("pem", header, path).with_context(|| {
                        format!(
                            "missing PEM model property {:?}/{}",
                            record.kind,
                            path.join("/")
                        )
                    })?;
                    let mut name = property.name.replace('-', "_");
                    if name == "type" {
                        name.push('_');
                    }
                    let ty =
                        if property.shape_kind.unwrap_or(property.value_type) == ValueKind::List {
                            "Vec<String>"
                        } else {
                            "String"
                        };
                    write_field(&mut output, &name, ty);
                }
            }
        }
        write_field(&mut output, "range", "Option<crate::range::Range>");
        output.push_str("}\n");
    }
    Ok(output)
}

pub(crate) fn run(check: bool) -> Result<ExitCode> {
    let rendered = render(default_registry())?;
    let path = repo_root().join(OUTPUT);
    if check {
        let current = fs::read_to_string(&path).with_context(|| format!("reading {OUTPUT}"))?;
        ensure!(
            current == rendered,
            "{OUTPUT} is stale; run cargo xtask gen-bigip-model"
        );
        println!("BIG-IP model: {OUTPUT} matches the schema and PEM annotations");
    } else if write_if_changed(&path, rendered)? {
        println!("wrote {OUTPUT}");
    }
    Ok(ExitCode::SUCCESS)
}
