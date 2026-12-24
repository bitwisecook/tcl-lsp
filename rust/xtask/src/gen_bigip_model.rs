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

mod apm;
mod auth;
mod canon;
mod cm;
mod dispatch;
mod gtm;
mod ltm;
mod net;
mod parsers;
mod pem;
mod placements;
mod security;
mod sys;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use tcl_bigip_schema::{AddressGrammar, BigipRegistry, ValueKind, default_registry};

use crate::util::{format_rust, repo_root, write_if_changed};

const PLACEMENTS: &str = "rust/xtask/src/gen_bigip_model/placements.tsv";
const SCHEMA_DISPATCH_OUTPUT: &str = "rust/tcl-bigip-schema/src/bigip/model_dispatch.rs";
const DISPATCH_WIDTHS: &str = "rust/xtask/src/gen_bigip_model/dispatch-widths.tsv";
const DISPATCH_ROUTES: &str = "rust/xtask/src/gen_bigip_model/dispatch-routes.tsv";
const MODULES: &[(&str, &[Record])] = &[
    ("apm", apm::RECORDS),
    ("auth", auth::RECORDS),
    ("cm", cm::RECORDS),
    ("gtm", gtm::RECORDS),
    ("ltm", ltm::RECORDS),
    ("net", net::RECORDS),
    ("pem", pem::RECORDS),
    ("security", security::RECORDS),
    ("sys", sys::RECORDS),
];
/// The header of a source file in bigip-conf-tree-rs.
const COMPANION_LICENCE: &str = "\
    // Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>\n\
    // SPDX-License-Identifier: MIT\n\n";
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
    PropertyFrom(&'static str, &'static [&'static str]),
    Model(&'static str, &'static str),
    StringDefault {
        name: &'static str,
        property: Option<&'static [&'static str]>,
        value: &'static str,
    },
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

struct ModelField {
    name: String,
    ty: &'static str,
    default: Option<&'static str>,
}

impl ModelField {
    fn new(name: &str, ty: &'static str) -> Self {
        Self {
            name: name.to_owned(),
            ty,
            default: None,
        }
    }
}

fn resolve_field(
    registry: &BigipRegistry,
    module: &str,
    header: Option<&str>,
    record_name: &str,
    field: Field,
) -> Result<ModelField> {
    let get = |header: Option<&str>, path: &[&str]| {
        header
            .and_then(|header| registry.property(module, header, path))
            .with_context(|| {
                format!(
                    "missing BIG-IP model property {record_name}/{}",
                    path.join("/")
                )
            })
    };
    let (header, path, name_override, ty) = match field {
        Field::Model(name, ty) => return Ok(ModelField::new(name, ty)),
        Field::StringDefault {
            name,
            property,
            value,
        } => {
            if let Some(path) = property {
                get(header, path)?;
            }
            return Ok(ModelField {
                default: Some(value),
                ..ModelField::new(name, "String")
            });
        }
        Field::Property(path) => (header, path, None, None),
        Field::PropertyAs(path, ty) => (header, path, None, Some(ty)),
        Field::PropertyNamed(path, name) => (header, path, Some(name), None),
        Field::PropertyFrom(owner, path) => (Some(owner), path, None, None),
    };
    let property = get(header, path)?;
    let name = name_override.map_or_else(
        || {
            let mut field_name = property.name.replace('-', "_");
            if matches!(field_name.as_str(), "type" | "filter") {
                field_name.push('_');
            }
            field_name
        },
        str::to_owned,
    );
    let ty = ty.unwrap_or_else(|| {
        if property.shape_kind.unwrap_or(property.value_type) == ValueKind::List
            || property.address_grammar == Some(AddressGrammar::EndpointList)
        {
            "Vec<String>"
        } else {
            "String"
        }
    });
    Ok(ModelField {
        name,
        ty,
        default: None,
    })
}

fn type_default(ty: &str) -> String {
    match ty {
        "String" => "String::new()".to_owned(),
        "i64" => "0".to_owned(),
        "bool" => "false".to_owned(),
        ty if ty.starts_with("Option<") => "None".to_owned(),
        ty if ty.starts_with("Vec<") => "Vec::new()".to_owned(),
        ty => format!("{ty}::default()"),
    }
}

fn write_record(output: &mut String, name: &str, fields: &[ModelField]) {
    let explicit_default = fields.iter().any(|field| field.default.is_some());
    let derived_default = if explicit_default { "" } else { ", Default" };
    let _ = writeln!(
        output,
        "\n/// `{name}`.\n#[derive(Debug, Clone, PartialEq{derived_default})]\npub struct {name} {{"
    );
    for ModelField {
        name: field, ty, ..
    } in fields
    {
        let _ = writeln!(output, "    /// `{field}`\n    pub {field}: {ty},");
    }
    output.push_str("}\n");
    if explicit_default {
        let _ = writeln!(
            output,
            "\nimpl Default for {name} {{\n    fn default() -> Self {{\n        Self {{"
        );
        for ModelField {
            name: field,
            ty,
            default,
        } in fields
        {
            let expression =
                default.map_or_else(|| type_default(ty), |value| format!("{value:?}.to_owned()"));
            let _ = writeln!(output, "            {field}: {expression},");
        }
        output.push_str("        }\n    }\n}\n");
    }
}

fn render(
    registry: &BigipRegistry,
    module: &str,
    records: &[Record],
    canonical: &mut String,
    scalar_parsers: &mut String,
) -> Result<(String, Vec<String>)> {
    let mut output = format!(
        "// @generated — do not edit.\n//! Generated BIG-IP `{module}` model structs.\n{HEADER}"
    );
    let mut names = Vec::<String>::new();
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
            names.last().is_none_or(|previous| previous < &name),
            "{module} model record names must be unique and sorted"
        );
        let mut fields = Vec::new();
        if !record.embedded {
            fields.push(ModelField::new("name", "String"));
            fields.push(ModelField::new("full_path", "String"));
        }
        for &field in record.fields {
            fields.push(resolve_field(registry, module, header, &name, field)?);
        }
        if !record.embedded {
            fields.push(ModelField::new("range", "Option<crate::range::Range>"));
        }
        write_record(&mut output, &name, &fields);
        canon::write_record(canonical, &name, &fields)?;
        parsers::write_record(scalar_parsers, &name, &fields);
        names.push(name);
    }
    Ok((output, names))
}

fn render_index(exports: &[(&str, Vec<String>)]) -> Result<String> {
    let mut output = String::from(
        "// @generated — do not edit.\n//! Generated BIG-IP model structs, grouped by tmsh module.\n\n",
    );
    for &(module, _) in exports {
        let _ = writeln!(output, "mod {module};");
    }
    output.push_str("pub mod canon;\npub mod dispatch;\npub mod object;\npub mod parsers;\n\n");
    for (module, names) in exports {
        let _ = writeln!(output, "pub use {module}::{{{}}};", names.join(", "));
    }
    output.push_str("pub use object::ModelObject;\n");
    format_rust(&output)
}

/// Render the schema's model dispatch, and with `model_dir` the typed model
/// that bigip-conf-tree-rs keeps in `src/model/gen`.
pub(crate) fn run(check: bool, model_dir: Option<&Path>) -> Result<ExitCode> {
    let registry = default_registry();
    let mut rendered = Vec::new();
    let mut exports = Vec::new();
    let mut canonical = String::from(canon::HEADER);
    let mut scalar_parsers = String::from(parsers::HEADER);
    for &(module, records) in MODULES {
        let (source, names) = render(
            registry,
            module,
            records,
            &mut canonical,
            &mut scalar_parsers,
        )?;
        rendered.push((format!("{module}.rs"), source));
        exports.push((module, names));
    }
    rendered.push(("mod.rs".to_owned(), render_index(&exports)?));
    rendered.push(("canon.rs".to_owned(), format_rust(&canonical)?));
    rendered.push(("parsers.rs".to_owned(), format_rust(&scalar_parsers)?));
    let root = repo_root();
    let placement_rows = fs::read_to_string(root.join(PLACEMENTS))
        .with_context(|| format!("reading {PLACEMENTS}"))?;
    let placements = placements::read(&placement_rows, &exports)?;
    rendered.push(("object.rs".to_owned(), placements::render(&placements)));
    let width_rows = fs::read_to_string(root.join(DISPATCH_WIDTHS))
        .with_context(|| format!("reading {DISPATCH_WIDTHS}"))?;
    let route_rows = fs::read_to_string(root.join(DISPATCH_ROUTES))
        .with_context(|| format!("reading {DISPATCH_ROUTES}"))?;
    let (model_dispatch, schema_dispatch) =
        dispatch::render(registry, &width_rows, &route_rows, &placements)?;
    rendered.push(("dispatch.rs".to_owned(), model_dispatch));
    let mut outputs: Vec<(PathBuf, String)> =
        vec![(root.join(SCHEMA_DISPATCH_OUTPUT), schema_dispatch)];
    if let Some(directory) = model_dir {
        outputs.extend(
            rendered
                .into_iter()
                .map(|(file, text)| (directory.join(file), format!("{COMPANION_LICENCE}{text}"))),
        );
    }
    for (path, rendered) in outputs {
        let output = path.strip_prefix(&root).unwrap_or(&path).display();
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
