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

//! Find All References, the code lens and rename for `TclOO` class names and
//! class members named outside the class's own `create` body, end to end.
//!
//! The rename tests apply the returned `WorkspaceEdit` and compare the result
//! with the program pinned against tclsh 8.6.18 and 9.0.4: the original and
//! the expected renamed program both run cleanly there, while leaving any of
//! the asserted words behind makes the renamed program fail.

use crate::common::helpers::*;
use crate::common::{Lsp, unique_uri};
use serde_json::Value;

/// `source` with every edit of `edits` that targets `uri` applied.
pub(crate) fn apply_edits(
    source: &str,
    edits: &std::collections::BTreeMap<String, Vec<Value>>,
    uri: &str,
) -> String {
    let mut ordered: Vec<Value> = edits.get(uri).cloned().unwrap_or_default();
    ordered.sort_by_key(|e| {
        std::cmp::Reverse((
            e["range"]["start"]["line"].as_i64(),
            e["range"]["start"]["character"].as_i64(),
        ))
    });
    ordered.iter().fold(source.to_owned(), |text, e| {
        apply_edit(&text, &e["range"], e["newText"].as_str().unwrap_or(""))
    })
}

/// Every `(uri, line, character)` start in a references / lens payload.
pub(crate) fn sites(result: &Value) -> std::collections::BTreeSet<(String, i64, i64)> {
    locations(result)
        .iter()
        .filter_map(|l| {
            let start = l.range.get("start")?;
            Some((
                l.uri.clone(),
                start.get("line")?.as_i64()?,
                start.get("character")?.as_i64()?,
            ))
        })
        .collect()
}

/// Resolve the code lens anchored at `line` in `uri`, returning its
/// `command` object (`{title, command, arguments}`).
pub(crate) fn resolve_lens_on_line(lsp: &mut Lsp, uri: &str, line: i64) -> Value {
    let all = match lsp.code_lens(uri) {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    let lens = all
        .iter()
        .find(|l| l["range"]["start"]["line"].as_i64() == Some(line))
        .unwrap_or_else(|| panic!("no lens anchored at line {line} of {uri}: {all:?}"))
        .clone();
    lsp.code_lens_resolve(lens)["command"].clone()
}

/// The resolved lens's displayed title and the locations it opens.
pub(crate) fn lens_title_and_sites(
    command: &Value,
) -> (String, std::collections::BTreeSet<(String, i64, i64)>) {
    let title = command["title"].as_str().unwrap_or_default().to_owned();
    let locations = command
        .get("arguments")
        .and_then(Value::as_array)
        .and_then(|a| a.get(2))
        .cloned()
        .unwrap_or(Value::Null);
    (title, sites(&locations))
}

// #2594 — `oo::define CLS …` in the class's own file.

const DEFINE_SRC: &str = "oo::class create A {\n    method run {} { return a }\n}\nset a [A new]\noo::class create K { superclass A }\noo::define A method extra {} { return x }\noo::define A {\n    method more {} { return y }\n}\n";

/// The #2594 repro. Renaming `A` without the two `oo::define A` words fails
/// at run time with `A does not refer to an object`; the full edit set runs.
#[test]
fn class_rename_rewrites_same_file_oo_define_words_2594() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, DEFINE_SRC);

    let refs = sites(&lsp.references(&uri, 0, 18, true));
    let expected: std::collections::BTreeSet<(String, i64, i64)> =
        [(0, 17), (3, 7), (4, 32), (5, 11), (6, 11)]
            .into_iter()
            .map(|(l, c)| (uri.clone(), l, c))
            .collect();
    assert_eq!(refs, expected);

    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 0));
    assert_eq!(title, "4 references");
    assert_eq!(lens_sites.len(), 4, "{lens_sites:?}");

    let edits = rename_edits(&lsp.rename(&uri, 0, 18, "Alpha"));
    assert_eq!(
        apply_edits(DEFINE_SRC, &edits, &uri),
        "oo::class create Alpha {\n    method run {} { return a }\n}\nset a [Alpha new]\noo::class create K { superclass Alpha }\noo::define Alpha method extra {} { return x }\noo::define Alpha {\n    method more {} { return y }\n}\n",
    );
}

// #2595 — member words in a document that only extends the class.

const SHAPE_SRC: &str = "oo::class create Shape {\n    method Area {} { return 0 }\n}\n";
const EXTENDER_SRC: &str = "oo::define Shape export Area\nset s [Shape new]\n$s Area\n";

/// The #2595 repro. Renaming `Area` without `export Area` leaves `Size`
/// unexported (uppercase), so `$s Size` fails with `unknown method "Size":
/// must be destroy`; with it, `cat a.tcl b.tcl | tclsh` runs.
#[test]
fn method_rename_rewrites_cross_file_export_word_2595() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, SHAPE_SRC);
    lsp.open_ready(&b, EXTENDER_SRC);

    let refs = sites(&lsp.references(&a, 1, 12, true));
    assert!(refs.contains(&(b.clone(), 0, 24)), "{refs:?}");
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &a, 1));
    assert_eq!(title, "2 references");
    assert!(lens_sites.contains(&(b.clone(), 0, 24)), "{lens_sites:?}");

    let edits = rename_edits(&lsp.rename(&a, 1, 12, "Size"));
    assert_eq!(
        apply_edits(SHAPE_SRC, &edits, &a),
        "oo::class create Shape {\n    method Size {} { return 0 }\n}\n",
    );
    assert_eq!(
        apply_edits(EXTENDER_SRC, &edits, &b),
        "oo::define Shape export Size\nset s [Shape new]\n$s Size\n",
    );
}

/// Negative guard: `oo::define Other export Area` names another class's
/// method and is neither a reference nor a rename target.
#[test]
fn cross_file_export_of_an_unrelated_class_is_not_a_reference_2595() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(
        &a,
        "oo::class create Shape {\n    method Area {} { return 0 }\n}\noo::class create Other {\n    method Area {} { return 1 }\n}\n",
    );
    lsp.open_ready(&b, "oo::define Other export Area\n");
    let refs = sites(&lsp.references(&a, 1, 12, true));
    assert!(!refs.iter().any(|(u, _, _)| *u == b), "{refs:?}");
    let edits = rename_edits(&lsp.rename(&a, 1, 12, "Size"));
    assert!(!edits.contains_key(&b), "{edits:?}");
}

// #2600 — the class lens agrees with Find All References across files.

/// The #2600 repro 2: three call-site references in `b.tcl` (`Widget new`,
/// `superclass Widget`, `oo::define Widget`), and the lens shows the same
/// three.
#[test]
fn cross_file_class_lens_matches_references_2600() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    let b = unique_uri("tcl");
    lsp.open_ready(&a, "oo::class create Widget {\n    method m {} {}\n}\n");
    lsp.open_ready(
        &b,
        "set w [Widget new]\noo::class create K { superclass Widget }\noo::define Widget method z {} {}\n",
    );
    let refs = sites(&lsp.references(&a, 0, 18, false));
    let expected: std::collections::BTreeSet<(String, i64, i64)> = [(0, 7), (1, 32), (2, 11)]
        .into_iter()
        .map(|(l, c)| (b.clone(), l, c))
        .collect();
    assert_eq!(refs, expected);
    let (title, lens_sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &a, 0));
    assert_eq!(title, "3 references");
    assert_eq!(lens_sites, refs);
}

/// The #2600 repro 1 rows, renamed together. tclsh: the renamed program runs
/// and prints `1 m 1` — the object's class changed, the introspection names
/// the renamed class, and the membership test holds.
#[test]
fn class_rename_rewrites_introspection_and_objdefine_class_words_2600() {
    let src = "oo::class create Widget {\n    method m {} { return m }\n}\nset o [oo::object new]\noo::objdefine $o class Widget\nset p [Widget new]\nputs \"[info object isa typeof $p Widget] [info class methods Widget] [info object class $o Widget]\"\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let edits = rename_edits(&lsp.rename(&uri, 0, 18, "Gadget"));
    assert_eq!(
        apply_edits(src, &edits, &uri),
        src.replace("Widget", "Gadget")
    );
}

// #2584 — a class created under a substituted name.

const DYNAMIC_CLASS_SRC: &str = "foreach n {A B C} {\n    oo::class create $n {\n        method start {} { return 0 }\n    }\n}\nset a [A new]\n$a start\n";

/// The #2584 repro with a call. The `$n` word is a read of the loop
/// variable, so it carries no class lens: References there answers for `n`.
/// `A new` still resolves to the class the loop creates, and the literal
/// method word keeps its lens. tclsh 8.6.18 and 9.0.5 run the program.
#[test]
fn substituted_class_name_has_no_class_lens_2584() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, DYNAMIC_CLASS_SRC);

    let lenses = match lsp.code_lens(&uri) {
        Value::Array(a) => a,
        other => panic!("expected lenses: {other:?}"),
    };
    let lines: Vec<i64> = lenses
        .iter()
        .filter_map(|l| l["range"]["start"]["line"].as_i64())
        .collect();
    assert_eq!(
        lines,
        [2],
        "only the method word is a lens anchor: {lenses:?}"
    );

    let variable: std::collections::BTreeSet<(String, i64, i64)> = [(0, 8), (1, 21)]
        .into_iter()
        .map(|(l, c)| (uri.clone(), l, c))
        .collect();
    assert_eq!(sites(&lsp.references(&uri, 1, 22, true)), variable);

    let class = sites(&lsp.references(&uri, 5, 7, true));
    assert!(class.contains(&(uri.clone(), 5, 7)), "{class:?}");
}
