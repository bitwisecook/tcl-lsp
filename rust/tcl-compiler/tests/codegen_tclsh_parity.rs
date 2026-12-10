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

//! The codegen corpus against tclsh (#2545).
//!
//! Each fixture under `tests/fixtures/codegen/matching/` compiles under the
//! `tcl8.5`, `tcl8.6`, `tcl9.0` and `tcl9.1` profiles and is compared, body by
//! body and instruction by instruction, with `tcl::unsupported::disassemble`
//! from the pinned tclsh of that release. The references are committed in
//! `tests/fixtures/codegen/tclsh/` (regenerate with
//! `python3 .claude/skills/bytecode-compare/bytecode_compare.py export` after
//! `scripts/capture/bytecode.sh`), so no tclsh is needed here.
//!
//! Every snippet must match, or be pinned in `mismatches.txt` with the
//! construct it differs in. A new mismatch fails, and so does a pin that now
//! matches: remove it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use tcl_compiler::codegen::format::format_module_asm;
use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_runtime_api::CompileService;

const RELEASES: [&str; 4] = ["8.5", "8.6", "9.0", "9.1"];

type Sections = Vec<Vec<String>>;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/codegen")
}

/// `(pc) mnemonic operands`, comment dropped and whitespace collapsed, as
/// `bytecode_compare.py` normalises a line.
fn normalise(line: &str) -> Option<String> {
    let text = line.trim();
    let rest = text.strip_prefix('(')?;
    let (pc, _) = rest.split_once(')')?;
    if pc.is_empty() || !pc.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let text = text
        .split_once("\t#")
        .or_else(|| text.split_once("  #"))
        .map_or(text, |(code, _)| code);
    Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Each `ByteCode` body's instructions: the top level first, then the
/// procedure bodies sorted by content, independent of listing order.
fn sections(listing: &str) -> Sections {
    let mut bodies: Sections = Vec::new();
    for line in listing.lines() {
        if line.starts_with("ByteCode ") {
            bodies.push(Vec::new());
        } else if let Some(instruction) = normalise(line)
            && let Some(body) = bodies.last_mut()
        {
            body.push(instruction);
        }
    }
    if bodies.len() > 1 {
        bodies[1..].sort();
    }
    bodies
}

/// The committed references of one release, by snippet.
fn references(release: &str) -> BTreeMap<String, Sections> {
    let text = fs::read_to_string(fixtures().join(format!("tclsh/tclsh{release}.txt")))
        .expect("committed tclsh references");
    let mut snippets: BTreeMap<String, Sections> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("=== ") {
            snippets.insert(name.to_owned(), vec![Vec::new()]);
            current = Some(name.to_owned());
        } else if let Some(body) = current.as_ref().and_then(|name| snippets.get_mut(name)) {
            if line == "--" {
                body.push(Vec::new());
            } else if let Some(last) = body.last_mut()
                && !line.starts_with('#')
            {
                last.push(line.to_owned());
            }
        }
    }
    snippets
}

/// `release snippet`, from each pin line `<release> <snippet> <construct…>`.
fn pins() -> BTreeSet<(String, String)> {
    fs::read_to_string(fixtures().join("tclsh/mismatches.txt"))
        .expect("pinned mismatches")
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut words = line.split_whitespace();
            let release = words.next().expect("release").to_owned();
            let snippet = words.next().expect("snippet").to_owned();
            assert!(words.next().is_some(), "pin without a construct: {line}");
            (release, snippet)
        })
        .collect()
}

fn ours(release: &str, source: &str) -> Sections {
    let profile = tcl_registry::model::ingress::resolve_environment(&format!("tcl{release}"))
        .analyser_profile();
    let module = BytecodeCompileService::for_profile(profile)
        .compile_for_profile(source, profile)
        .expect("compiles");
    sections(&format_module_asm(&module))
}

#[test]
fn codegen_corpus_matches_tclsh_or_is_pinned() {
    let corpus = fixtures().join("matching");
    let mut names: Vec<String> = fs::read_dir(&corpus)
        .expect("corpus")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "tcl"))
        .map(|path| {
            path.file_stem()
                .expect("stem")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();

    let mut mismatched = BTreeSet::new();
    for release in RELEASES {
        let references = references(release);
        for name in &names {
            let expected = references
                .get(name)
                .unwrap_or_else(|| panic!("no tclsh {release} reference for {name}"));
            let source = fs::read_to_string(corpus.join(format!("{name}.tcl"))).expect("fixture");
            if &ours(release, &source) != expected {
                mismatched.insert((release.to_owned(), name.clone()));
            }
        }
    }

    let pinned = pins();
    let new: Vec<_> = mismatched.difference(&pinned).collect();
    let fixed: Vec<_> = pinned.difference(&mismatched).collect();
    assert!(
        new.is_empty() && fixed.is_empty(),
        "codegen corpus against tclsh:\n  newly differing (fix, or pin with its construct): {new:?}\n  \
         now matching (remove the pin): {fixed:?}"
    );
}
