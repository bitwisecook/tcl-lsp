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

//! Render the object enum from the ordered configuration placements.

use std::collections::HashSet;
use std::fmt::Write as _;

use anyhow::{Context, Result, ensure};

const HEADER: &str = r"// @generated — do not edit.
//! Generated `ModelObject` enum over every placed BIG-IP kind.

// Generated file: the wide enum variant, glob re-exports, and long match arms
// are inherent to codegen and not hand-fixable without editing the generator.
#![allow(clippy::large_enum_variant)]
#![allow(clippy::wildcard_imports, clippy::too_many_lines)]

use super::*;
use crate::model::{BigipGenericObject, BigipMinimalObject};

/// A parsed BIG-IP object of any kind, as produced by the driver.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelObject {
";

const CANON_HEADER: &str = r#"
impl ModelObject {
    /// Canonical `"d"` field map for this object.
    #[must_use]
    pub fn canon_fields(&self) -> serde_json::Value {
        use crate::canonical::Canon;
        match self {
"#;

pub(super) fn read<'a>(
    input: &'a str,
    exports: &[(&str, Vec<String>)],
) -> Result<Vec<(&'a str, &'a str)>> {
    let model_types: HashSet<_> = exports
        .iter()
        .flat_map(|(_, names)| names.iter().map(String::as_str))
        .chain(["BigipGenericObject", "BigipMinimalObject"])
        .collect();
    let mut placements = Vec::new();
    let mut tables = HashSet::new();
    for (index, line) in input.lines().enumerate() {
        let content = line.trim_start();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let number = index + 1;
        let (table, model) = line
            .split_once('\t')
            .with_context(|| format!("placement row {number} needs a table and payload"))?;
        ensure!(
            table.starts_with(|ch: char| ch.is_ascii_lowercase())
                && table
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
            "invalid BIG-IP placement table {table:?} on row {number}"
        );
        ensure!(
            tables.insert(table),
            "duplicate BIG-IP placement table {table:?} on row {number}"
        );
        ensure!(
            model_types.contains(model),
            "unknown BIG-IP placement payload {model:?} for {table:?} on row {number}"
        );
        placements.push((table, model));
    }
    ensure!(
        !placements.is_empty(),
        "the BIG-IP placement table is empty"
    );
    Ok(placements)
}

pub(super) fn variant_name(model: &str) -> &str {
    match model {
        "BigipGenericObject" => "Generic",
        "BigipMinimalObject" => "Minimal",
        model => model.strip_prefix("Bigip").unwrap_or(model),
    }
}

pub(super) fn render(placements: &[(&str, &str)]) -> String {
    let mut seen = HashSet::new();
    let variants: Vec<_> = placements
        .iter()
        .copied()
        .filter(|&(_, model)| seen.insert(model))
        .map(|(_, model)| (variant_name(model), model))
        .collect();

    let mut output = String::from(HEADER);
    for (variant, model) in &variants {
        let _ = writeln!(output, "    /// `{model}`.\n    {variant}({model}),");
    }
    output.push_str("}\n");
    output.push_str(CANON_HEADER);
    for (variant, _) in variants {
        let _ = writeln!(
            output,
            "            Self::{variant}(v) => v.canon_fields(),"
        );
    }
    output.push_str("        }\n    }\n}\n");
    output
}
