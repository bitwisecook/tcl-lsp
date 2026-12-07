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

mod auth;
mod gtm;
mod net;
mod pem;
mod sys;

use std::fmt::Write as _;
use std::fs;
use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use tcl_bigip_schema::{AddressGrammar, BigipRegistry, ValueKind, default_registry};

use crate::util::{repo_root, write_if_changed};

const OUTPUT_DIR: &str = "rust/tcl-bigip/src/model/gen";
const MODULES: &[(&str, &[Record])] = &[
    ("auth", auth::RECORDS),
    ("gtm", gtm::RECORDS),
    ("net", net::RECORDS),
    ("pem", pem::RECORDS),
    ("sys", sys::RECORDS),
];
const HEADER: &str = "\n\
    // Generated BIG-IP config records are flat data structs of\n\
    // independent, orthogonal boolean attributes (mirroring the tmsh\n\
    // object schema) — not state machines, so struct_excessive_bools is\n\
    // a false positive here and is allowed deliberately.\n\
    #![allow(clippy::struct_excessive_bools)]\n\
    #![allow(unused_imports)]
\n\
    use super::*;\n";

struct Record {
    kind: Option<&'static str>,
    name: Option<&'static str>,
    embedded: bool,
    fields: &'static [Field],
}

#[derive(Clone, Copy)]
enum Field {
    Property(&'static [&'static str]),
    PropertyAs(&'static [&'static str], &'static str),
    PropertyNamed(&'static [&'static str], &'static str),
    Model(&'static str, &'static str),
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

fn render(registry: &BigipRegistry, module: &str, records: &[Record]) -> Result<String> {
    let mut output = format!(
        "// @generated — do not edit.\n//! Generated BIG-IP `{module}` model structs.\n{HEADER}"
    );
    let mut previous = String::new();
    for record in records {
        let (name, header) = if let Some(kind) = record.kind {
            let object = registry
                .get(kind)
                .with_context(|| format!("missing BIG-IP model kind {kind:?}"))?;
            let [(owner, header)] = object.header_types else {
                anyhow::bail!("expected one header for {kind:?}");
            };
            ensure!(
                *owner == module,
                "expected {kind:?} in schema module {module:?}"
            );
            let name = record
                .name
                .map_or_else(|| type_name(object.kind()), str::to_owned);
            (name, Some(*header))
        } else {
            let name = record.name.context("a model-only record needs a name")?;
            (name.to_owned(), None)
        };
        ensure!(
            name > previous,
            "{module} model record names must be unique and sorted"
        );
        let _ = writeln!(
            output,
            "\n/// `{name}`.\n#[derive(Debug, Clone, PartialEq, Default)]\npub struct {name} {{"
        );
        write_field(&mut output, "name", "String");
        if !record.embedded {
            write_field(&mut output, "full_path", "String");
        }
        for &field in record.fields {
            let (path, name_override, ty) = match field {
                Field::Model(field_name, ty) => {
                    write_field(&mut output, field_name, ty);
                    continue;
                }
                Field::Property(path) => (path, None, None),
                Field::PropertyAs(path, ty) => (path, None, Some(ty)),
                Field::PropertyNamed(path, name) => (path, Some(name), None),
            };
            let property = header
                .and_then(|header| registry.property(module, header, path))
                .with_context(|| {
                    format!("missing BIG-IP model property {name}/{}", path.join("/"))
                })?;
            let mut field_name = property.name.replace('-', "_");
            if matches!(field_name.as_str(), "type" | "filter") {
                field_name.push('_');
            }
            let ty = ty.unwrap_or_else(|| {
                if property.shape_kind.unwrap_or(property.value_type) == ValueKind::List
                    || property.address_grammar == Some(AddressGrammar::EndpointList)
                {
                    "Vec<String>"
                } else {
                    "String"
                }
            });
            write_field(&mut output, name_override.unwrap_or(&field_name), ty);
        }
        if !record.embedded {
            write_field(&mut output, "range", "Option<crate::range::Range>");
        }
        output.push_str("}\n");
        previous = name;
    }
    Ok(output)
}

pub(crate) fn run(check: bool) -> Result<ExitCode> {
    let registry = default_registry();
    let rendered = MODULES
        .iter()
        .map(|&(module, records)| render(registry, module, records).map(|text| (module, text)))
        .collect::<Result<Vec<_>>>()?;
    let root = repo_root();
    for (module, rendered) in rendered {
        let output = format!("{OUTPUT_DIR}/{module}.rs");
        let path = root.join(&output);
        if check {
            let current = fs::read_to_string(&path).with_context(|| format!("reading {output}"))?;
            ensure!(
                current == rendered,
                "{output} is stale; run cargo xtask gen-bigip-model"
            );
            println!("BIG-IP model: {output} matches the schema and annotations");
        } else {
            let status = if write_if_changed(&path, rendered)? {
                "wrote"
            } else {
                "unchanged"
            };
            println!("BIG-IP model: {status} {output}");
        }
    }
    Ok(ExitCode::SUCCESS)
}
