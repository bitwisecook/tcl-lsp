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

//! `licence-headers`: our own code carries the AGPL header, hand-written and
//! generated alike (CONTRIBUTING.md).
//!
//! Every tracked file of a code kind in [`HEADED_KINDS`] must carry an SPDX
//! licence line in its opening comment block: `AGPL-3.0-or-later`, the
//! project's licence, unless the file names another (the Zed extension is
//! `GPL-3.0-or-later`). A Rust file under `AGPL-3.0-or-later` carries the
//! whole notice in that block too, not just the SPDX line. Generators write
//! the header with [`crate::util::license_banner`]. Hand-written Tcl here is
//! mostly test input, corpora and probe iRules run or uploaded verbatim, so a
//! Tcl file is held to the header only when that block marks it generated
//! (`@generated` or "do not edit"). Exempt: vendored code, test fixtures,
//! corpora, samples, the files a third-party tool writes (tree-sitter's
//! grammar sources), and [`THIRD_PARTY`]. Kinds whose files carry no header
//! here (JSON, Markdown, Zed queries) are not checked.

use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};

use crate::util::{license_banner, repo_root};

const SPDX: &str = "SPDX-License-Identifier:";

const AGPL: &str = "AGPL-3.0-or-later";

/// The code kinds whose every file carries the header.
const HEADED_KINDS: &[&str] = &[
    "c", "css", "el", "h", "js", "kt", "kts", "mjs", "mts", "py", "pyi", "rs", "sh", "ts",
];

/// The code kinds held to the header only where a file is marked generated.
const GENERATED_ONLY_KINDS: &[&str] = &["tcl"];

/// Path segments whose files are exempt: vendored code, test fixtures, corpora
/// and samples.
const EXEMPT_SEGMENTS: &[&str] = &[
    "corpus",
    "fixture",
    "fixtures",
    "node_modules",
    "samples",
    "testdata",
    "vendor",
];

/// Third-party code outside a `vendor` directory, which keeps its own notices.
const THIRD_PARTY: &[&str] = &[
    // The Eclipse Layout Kernel, bundled for the report's diagrams.
    "rust/bigip-report-gen/assets/elk.bundled.js",
    // wasm-bindgen's JavaScript glue for the f5query module.
    "rust/bigip-report-gen/assets/f5query_wasm.js",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rule {
    Always,
    /// [`Rule::Always`], and under the AGPL the whole notice.
    FullNotice,
    WhenGenerated,
}

fn rule(path: &str) -> Option<Rule> {
    let (_, ext) = path.rsplit_once('.')?;
    if ext == "rs" {
        Some(Rule::FullNotice)
    } else if HEADED_KINDS.contains(&ext) {
        Some(Rule::Always)
    } else if GENERATED_ONLY_KINDS.contains(&ext) {
        Some(Rule::WhenGenerated)
    } else {
        None
    }
}

fn is_exempt(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    THIRD_PARTY.contains(&path)
        || segments
            .iter()
            .any(|s| EXEMPT_SEGMENTS.contains(s) || s.starts_with("testFixture"))
        || segments.windows(2).any(|w| w == ["tests", "data"])
        // tree-sitter writes everything under a grammar's `src/`.
        || matches!(segments.as_slice(), ["grammars", _, "src", ..])
}

/// The file's opening comment block: the comment and blank lines before its
/// first line of code.
fn leading_comments(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim_start).take_while(|line| {
        line.is_empty()
            || ["//", "/*", "*", "#", ";"]
                .iter()
                .any(|token| line.starts_with(token))
    })
}

/// The words of the AGPL notice's three paragraphs, as
/// [`license_banner`] writes them.
fn agpl_notice() -> String {
    words(
        license_banner("")
            .lines()
            .skip(2)
            .take_while(|line| !line.contains(SPDX)),
    )
}

/// The words of `lines`, comment markers dropped, so a notice wrapped or
/// commented differently still reads as the same notice.
fn words<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    lines
        .map(|line| {
            line.trim()
                .trim_start_matches(['/', '*'])
                .trim_end_matches("*/")
        })
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `text` lacks the header `rule` asks of it.
fn lacks_header(text: &str, rule: Rule) -> bool {
    let mut generated = false;
    for line in leading_comments(text) {
        if let Some((_, licence)) = line.split_once(SPDX) {
            return rule == Rule::FullNotice
                && licence.trim_end_matches("*/").trim() == AGPL
                && !words(leading_comments(text)).contains(&agpl_notice());
        }
        let lower = line.to_lowercase();
        generated |= lower.contains("@generated") || lower.contains("do not edit");
    }
    rule != Rule::WhenGenerated || generated
}

fn tracked_files() -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(repo_root())
        .output()
        .context("running git ls-files")?;
    if !output.status.success() {
        bail!("git ls-files failed: {}", output.status);
    }
    Ok(String::from_utf8(output.stdout)
        .context("git ls-files output is not UTF-8")?
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

pub fn run() -> Result<ExitCode> {
    let root = repo_root();
    let mut missing = Vec::new();
    let mut checked = 0_usize;
    for path in tracked_files()? {
        let Some(rule) = rule(&path).filter(|_| !is_exempt(&path)) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(root.join(&path)) else {
            continue;
        };
        checked += 1;
        if lacks_header(&String::from_utf8_lossy(&bytes), rule) {
            missing.push(path);
        }
    }
    if missing.is_empty() {
        eprintln!("OK: all {checked} checked code file(s) carry a licence header.");
        return Ok(ExitCode::SUCCESS);
    }
    eprintln!(
        "{} code file(s) lack a licence header, or a Rust file's lacks the whole AGPL notice. \
         Copy the AGPL one from a file of the same kind; a generator writes it with \
         `util::license_banner`. See CONTRIBUTING.md:",
        missing.len()
    );
    for path in &missing {
        eprintln!("  {path}");
    }
    Ok(ExitCode::from(1))
}

#[cfg(test)]
mod tests {
    use super::{Rule, is_exempt, lacks_header, rule};

    const HEADER: &str = "// SPDX-License-Identifier: AGPL-3.0-or-later\n\n";

    #[test]
    fn code_needs_the_header_whether_or_not_it_is_generated() {
        assert!(lacks_header("fn f() {}\n", Rule::Always));
        assert!(lacks_header(
            "// @generated — do not edit.\nfn f() {}\n",
            Rule::Always
        ));
        assert!(!lacks_header(
            &format!("{HEADER}fn f() {{}}\n"),
            Rule::Always
        ));
        assert!(!lacks_header(
            "#!/usr/bin/env bash\n# SPDX-License-Identifier: AGPL-3.0-or-later\n",
            Rule::Always
        ));
        assert!(!lacks_header(
            "// SPDX-License-Identifier: GPL-3.0-or-later\n\nfn f() {}\n",
            Rule::Always
        ));
    }

    /// A Rust file under the AGPL carries the whole notice before its code:
    /// the SPDX line alone, or a notice missing a paragraph, is not enough.
    /// A Rust file under another licence keeps its own notice.
    #[test]
    fn agpl_rust_needs_the_whole_notice_before_the_code() {
        let rust = rule("rust/example.rs").expect("a Rust file is checked");
        let notice = crate::util::license_banner("//");
        assert!(!lacks_header(&format!("{notice}\nfn f() {{}}\n"), rust));
        assert!(lacks_header(&format!("{HEADER}fn f() {{}}\n"), rust));
        for paragraph in [
            "// You should have received a copy of the GNU Affero General Public License\n\
             // along with this program.  If not, see <https://www.gnu.org/licenses/>.\n",
            "// but WITHOUT ANY WARRANTY; without even the implied warranty of\n",
        ] {
            assert!(notice.contains(paragraph));
            assert!(lacks_header(&notice.replace(paragraph, ""), rust));
        }
        assert!(lacks_header(
            &format!("{HEADER}fn f() {{}}\n{notice}"),
            rust
        ));
        assert!(!lacks_header(
            "// SPDX-License-Identifier: MIT\n\nfn f() {}\n",
            rust
        ));
        assert!(lacks_header("fn f() {}\n", rust));
        assert_eq!(rule("editors/vscode/src/a.ts"), Some(Rule::Always));
        assert!(!lacks_header(
            &format!("{HEADER}const x = 1;\n"),
            Rule::Always
        ));
    }

    #[test]
    fn tcl_needs_the_header_only_when_marked_generated() {
        assert!(!lacks_header("set x 1\n", Rule::WhenGenerated));
        assert!(lacks_header(
            "# DO NOT EDIT — generated\nset x 1\n",
            Rule::WhenGenerated
        ));
        assert!(!lacks_header(
            "# SPDX-License-Identifier: AGPL-3.0-or-later\n\n# @generated\n",
            Rule::WhenGenerated
        ));
    }

    #[test]
    fn only_the_opening_comment_block_counts() {
        assert!(!lacks_header(
            "proc p {} {}\n# @generated\n",
            Rule::WhenGenerated
        ));
        assert!(lacks_header(
            "fn f() {}\n// SPDX-License-Identifier: AGPL-3.0-or-later\n",
            Rule::Always
        ));
    }

    #[test]
    fn kinds_and_exemptions() {
        assert_eq!(
            rule("editors/vscode/src/generated/featureDefaults.ts"),
            Some(Rule::Always)
        );
        assert_eq!(
            rule("rust/tcl-irule-test/tcl/runner.tcl"),
            Some(Rule::WhenGenerated)
        );
        assert_eq!(rule("editors/vscode/src/generated/iruleEvents.json"), None);
        assert!(is_exempt("runtime/rust/vendor/tcl_library/init.tcl"));
        assert!(is_exempt("rust/f5-cli/tests/fixtures/a.rs"));
        assert!(is_exempt("rust/tcl-dialect/tests/data/oracle.tcl"));
        assert!(is_exempt("editors/vscode/testFixture/a.tcl"));
        assert!(is_exempt("grammars/tree-sitter-apl/src/parser.c"));
        assert!(is_exempt("rust/bigip-report-gen/assets/f5query_wasm.js"));
        assert!(!is_exempt("grammars/tree-sitter-apl/grammar.js"));
        assert!(!is_exempt("rust/tcl-registry/src/event_facts/generated.rs"));
    }
}
