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

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};
use rustc_lexer::TokenKind;

/// The value-transfer driver: the analysis owner of lifting an invocation onto
/// lattice inputs and validating the registry's answer.
const OWNER_CRATE: &str = "rust/tcl-analysis/src/";
const OWNER_MODULE: &str = "`tcl_analysis::value_transfer`";
const DRIVER_ITEMS: &[&str] = &[
    "evaluate_lifted",
    "validate_outcome",
    "finite_inputs",
    "LiftedAnswer",
    "PinnedInputs",
];
const OWNER_DOCUMENTS: &[&str] = &[
    "docs/design/contracts/project-layout.md",
    "docs/design/contracts/shared-utility-contracts-rust.md",
];

pub(super) fn problems(root: &Path) -> Result<Vec<String>> {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "rust/*.rs",
        ])
        .output()
        .context("list Rust sources for the value-transfer driver check")?;
    ensure!(
        output.status.success(),
        "git ls-files failed for the value-transfer driver check"
    );
    let mut problems = Vec::new();
    for path in String::from_utf8(output.stdout)?
        .split('\0')
        .filter(|path| !path.is_empty() && !path.starts_with(OWNER_CRATE))
    {
        let full = root.join(path);
        if !full.is_file() {
            continue;
        }
        let source =
            fs::read_to_string(&full).with_context(|| format!("read {}", full.display()))?;
        for item in defined_driver_items(&source) {
            problems.push(format!(
                "{path} defines value-transfer driver item `{item}`; it belongs in {OWNER_MODULE}"
            ));
        }
    }
    for document in OWNER_DOCUMENTS {
        let text =
            fs::read_to_string(root.join(document)).with_context(|| format!("read {document}"))?;
        if !names_owner(&text) {
            problems.push(format!(
                "{document} does not name {OWNER_MODULE} as the value-transfer driver owner"
            ));
        }
    }
    Ok(problems)
}

fn names_owner(text: &str) -> bool {
    text.lines()
        .any(|line| line.contains(OWNER_MODULE) && line.contains("driver"))
}

fn defined_driver_items(source: &str) -> BTreeSet<&'static str> {
    let mut rest = source;
    let mut keyword = false;
    let mut found = BTreeSet::new();
    for token in rustc_lexer::tokenize(source) {
        let (lexeme, tail) = rest.split_at(token.len);
        rest = tail;
        if matches!(
            token.kind,
            TokenKind::Whitespace | TokenKind::LineComment | TokenKind::BlockComment { .. }
        ) {
            continue;
        }
        if keyword && let Some(item) = DRIVER_ITEMS.iter().find(|item| **item == lexeme) {
            found.insert(*item);
        }
        keyword = matches!(lexeme, "fn" | "struct" | "enum" | "type" | "trait");
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_definitions_of_driver_items_are_reported() {
        let source = r#"
            use tcl_analysis::value_transfer::evaluate_lifted;
            // fn validate_outcome() {}
            let text = "struct LiftedAnswer";
            pub fn finite_inputs() {}
            pub(crate) enum /* split */ PinnedInputs {}
            fn evaluate_lifted_twice() {}
        "#;
        assert_eq!(
            defined_driver_items(source),
            BTreeSet::from(["finite_inputs", "PinnedInputs"])
        );
    }

    #[test]
    fn an_owner_document_names_the_driver_module_on_one_line() {
        assert!(names_owner(
            "The value-transfer driver lives in `tcl_analysis::value_transfer`."
        ));
        assert!(!names_owner(
            "`tcl_analysis::value_transfer`\nholds the driver"
        ));
    }
}
