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

//! The split compiler crates name their API: no `#[doc(hidden)]` item, except
//! one gated on the `test-support` feature (plan item 283).

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use super::Package;

/// The crates split out of `tcl-compiler` and the code generators above them.
const SPLIT_CRATES: &[&str] = &[
    "tcl-source",
    "tcl-names",
    "tcl-values",
    "tcl-model",
    "tcl-ir",
    "tcl-binding",
    "tcl-lowering",
    "tcl-analysis",
    "tcl-compiler",
    "tcl-native-plan",
    "tcl-optimiser",
    "tcl-diagnostics",
    "tcl-codegen",
    "tcl-compile",
];

pub(super) fn problems(packages: &[Package]) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for package in packages
        .iter()
        .filter(|package| SPLIT_CRATES.contains(&package.name.as_str()))
    {
        let Some(directory) = package.manifest_path.parent() else {
            continue;
        };
        let mut pending = vec![directory.join("src")];
        while let Some(path) = pending.pop() {
            if path.is_dir() {
                for entry in
                    fs::read_dir(&path).with_context(|| format!("read {}", path.display()))?
                {
                    pending.push(entry?.path());
                }
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let source = fs::read_to_string(&path)
                    .with_context(|| format!("read {}", path.display()))?;
                for line in hidden_lines(&source) {
                    problems.push(format!(
                        "{}:{line}: `#[doc(hidden)]` in split crate `{}`: name the item in the crate's API module or narrow it (plan item 283)",
                        display(&path),
                        package.name
                    ));
                }
            }
        }
    }
    problems.sort();
    Ok(problems)
}

fn display(path: &Path) -> String {
    let text = path.display().to_string();
    text.find("/rust/")
        .map_or(text.clone(), |at| text[at + 1..].to_owned())
}

/// One-based lines carrying `#[doc(hidden)]` whose attribute stack has no
/// `test-support` gate.
fn hidden_lines(source: &str) -> Vec<usize> {
    let lines: Vec<&str> = source.lines().map(str::trim).collect();
    let is_attribute = |line: &str| line.starts_with("#[");
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if !line.starts_with("#[doc(hidden)]") {
            continue;
        }
        let mut start = index;
        while start > 0 && is_attribute(lines[start - 1]) {
            start -= 1;
        }
        let mut end = index;
        while end + 1 < lines.len() && is_attribute(lines[end + 1]) {
            end += 1;
        }
        let gated = lines[start..=end]
            .iter()
            .any(|attribute| attribute.starts_with("#[cfg(") && attribute.contains("test-support"));
        if !gated {
            found.push(index + 1);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ungated_hidden_items_are_reported() {
        let source = "\
#[doc(hidden)]
pub fn exposed() {}
#[cfg(any(test, feature = \"test-support\"))]
#[doc(hidden)]
pub fn fixture() {}
// #[doc(hidden)] in a comment
#[must_use]
#[doc(hidden)]
pub fn also_exposed() -> u8 { 0 }
";
        assert_eq!(hidden_lines(source), [1, 8]);
    }
}
