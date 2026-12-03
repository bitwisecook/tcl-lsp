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

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};
use rustc_lexer::TokenKind;

use super::Package;
use crate::util::tsv;

pub(super) fn violations(root: &Path, packages: &[Package]) -> Result<BTreeSet<String>> {
    let directories: BTreeMap<_, _> = packages
        .iter()
        .filter_map(|package| {
            let directory = package.manifest_path.parent()?.strip_prefix(root).ok()?;
            Some((directory, package.name.as_str()))
        })
        .collect();
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "*.rs",
        ])
        .output()
        .context("list Rust sources for the Salsa ownership check")?;
    ensure!(
        output.status.success(),
        "git ls-files failed for the Salsa ownership check"
    );

    let mut violations = BTreeSet::new();
    for path in String::from_utf8(output.stdout)?
        .split('\0')
        .filter(|path| !path.is_empty())
    {
        let relative = Path::new(path);
        let Some(&owner) = relative.ancestors().find_map(|dir| directories.get(dir)) else {
            continue;
        };
        // tcl-lsp-db is the current name of tcl-db.
        if matches!(owner, "tcl-db" | "tcl-lsp-db" | "tcl-lsp-session") {
            continue;
        }
        let full = root.join(relative);
        if !full.is_file() {
            continue;
        }
        let source =
            fs::read_to_string(&full).with_context(|| format!("read {}", full.display()))?;
        if !source.contains("salsa") {
            continue;
        }
        let count = paths(&source);
        if count > 0 {
            violations.insert(tsv::record([
                "salsa",
                owner,
                path,
                "source",
                &count.to_string(),
            ]));
        }
    }
    Ok(violations)
}

fn paths(source: &str) -> usize {
    let mut rest = source;
    let mut previous = ("", "");
    let mut count = 0;
    for token in rustc_lexer::tokenize(source) {
        let (lexeme, tail) = rest.split_at(token.len);
        rest = tail;
        if matches!(
            token.kind,
            TokenKind::Whitespace | TokenKind::LineComment | TokenKind::BlockComment { .. }
        ) {
            continue;
        }
        if matches!(previous, ("salsa" | "r#salsa", ":")) && lexeme == ":" {
            count += 1;
        }
        previous = (previous.1, lexeme);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_salsa_path_tokens_are_counted() {
        let source = r##"
            // salsa::Comment
            let example = r#"salsa::String"#;
            use salsa /* whitespace */ ::Database;
            #[r#salsa::tracked]
        "##;
        assert_eq!(paths(source), 2);
    }
}
