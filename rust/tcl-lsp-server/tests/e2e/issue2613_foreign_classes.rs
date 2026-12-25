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

//! #2613 (b): an instance of a class **another file** creates is checked
//! against that class.
//!
//! ```text
//! # lib.tcl
//! oo::class create Store {
//!     method put {k} { return $k }
//! }
//! # app.tcl
//! source lib.tcl
//! set s [Store new]
//! $s put a
//! $s nosuch
//! $s put
//! ```
//!
//! tclsh 8.6.18 / 9.0.4: `$s nosuch` fails `unknown method "nosuch": must
//! be destroy or put`, and `$s put` fails `wrong # args: should be
//! "::oo::Obj12 put k"`. Before the fix `app.tcl` drew neither: the class
//! lived in another document, so the instance went unchecked.

use crate::common::{Lsp, unique_uri};
use serde_json::Value;
use std::time::Duration;

/// The library half of the repro.
const LIB: &str = "oo::class create Store {\n    method put {k} { return $k }\n}\n";

/// `(code, 0-based line, 0-based character)` of every diagnostic, sorted.
fn positioned(diags: &[Value]) -> Vec<(String, u64, u64)> {
    let mut out: Vec<(String, u64, u64)> = diags
        .iter()
        .map(|d| {
            let start = &d["range"]["start"];
            (
                d["code"].as_str().unwrap_or_default().to_owned(),
                start["line"].as_u64().unwrap_or_default(),
                start["character"].as_u64().unwrap_or_default(),
            )
        })
        .collect();
    out.sort();
    out
}

fn has(diags: &[Value], code: &str) -> bool {
    diags.iter().any(|d| d["code"].as_str() == Some(code))
}

/// The push channel's settled set and the pull channel's, which must agree.
fn pushed_and_pulled(
    lsp: &mut Lsp,
    uri: &str,
    ready: impl Fn(&[Value]) -> bool,
) -> [(&'static str, Vec<Value>); 2] {
    let pushed = lsp.await_diagnostics_settled(uri, Duration::from_secs(20), ready);
    let pulled = lsp.pull_diagnostics(uri);
    [("push", pushed), ("pull", pulled)]
}

/// W308 on the missing method, E002 on the short call, and neither a W123
/// on `Store` nor a W307 on `$s` (0-based positions).
#[test]
fn an_instance_of_a_class_another_file_creates_is_checked() {
    let mut lsp = Lsp::tcl();
    let lib = unique_uri("tcl");
    lsp.open_ready(&lib, LIB);
    let app = unique_uri("tcl");
    let lib_name = lib.rsplit('/').next().unwrap_or(&lib).to_owned();
    lsp.open_ready(
        &app,
        &format!("source {lib_name}\nset s [Store new]\n$s put a\n$s nosuch\n$s put\n"),
    );
    for (surface, diags) in pushed_and_pulled(&mut lsp, &app, |d| has(d, "W308")) {
        assert_eq!(
            positioned(&diags),
            vec![("E002".to_owned(), 4, 0), ("W308".to_owned(), 3, 3),],
            "[{surface}] {diags:?}"
        );
    }
}

/// The same-file abstentions hold for a foreign class: with an `unknown`
/// method any name dispatches (tclsh runs `$s anything` clean), so W308
/// stays silent while the arity of a declared method is still checked.
#[test]
fn a_foreign_class_with_an_unknown_method_draws_no_w308() {
    let mut lsp = Lsp::tcl();
    let lib = unique_uri("tcl");
    lsp.open_ready(
        &lib,
        "oo::class create Store {\n    method put {k} {}\n    method unknown {args} {}\n}\n",
    );
    let app = unique_uri("tcl");
    lsp.open_ready(&app, "set s [Store new]\n$s anything\n$s put\n");
    for (surface, diags) in pushed_and_pulled(&mut lsp, &app, |d| has(d, "E002")) {
        assert_eq!(
            positioned(&diags),
            vec![("E002".to_owned(), 2, 0)],
            "[{surface}] {diags:?}"
        );
    }
}

/// An edit to the defining document republishes the instance's document:
/// adding `nosuch` to `Store` retracts the W308.
#[test]
fn editing_the_class_republishes_its_users() {
    let mut lsp = Lsp::tcl();
    let lib = unique_uri("tcl");
    lsp.open_ready(&lib, LIB);
    let app = unique_uri("tcl");
    lsp.open_ready(&app, "set s [Store new]\n$s nosuch\n$s put\n");
    lsp.await_diagnostics_settled(&app, Duration::from_secs(20), |d| has(d, "W308"));
    lsp.replace_document(
        &lib,
        2,
        "oo::class create Store {\n    method put {k} {}\n    method nosuch {} {}\n}\n",
    );
    // E002 on `$s put` marks the deep pass, so the absence is not vacuous.
    let after = lsp.await_diagnostics_settled(&app, Duration::from_secs(20), |d| {
        has(d, "E002") && !has(d, "W308")
    });
    assert!(!has(&after, "W308"), "{after:?}");
    let pulled = lsp.pull_diagnostics(&app);
    assert!(has(&pulled, "E002") && !has(&pulled, "W308"), "{pulled:?}");
}

#[test]
fn computed_sources_settle_cross_file_arity_and_link_to_the_library() {
    let mut lsp = Lsp::tcl();
    let root = unique_uri("tcl");
    let lib = format!("{root}/lib.tcl");
    lsp.open_ready(&lib, "proc helper {x} { return $x }\n");
    for (name, setup, path, line) in [
        (
            "script",
            "",
            "[file join [file dirname [info script]] lib.tcl]",
            2,
        ),
        (
            "var",
            "set dir [file dirname [info script]]\n",
            "$dir/lib.tcl",
            3,
        ),
        (
            "normalise",
            "",
            "[file normalize [file join [file dirname [info script]] sub .. lib.tcl]]",
            2,
        ),
        (
            "argv0",
            "",
            "[file join [file dirname $::argv0] lib.tcl]",
            2,
        ),
    ] {
        let app = format!("{root}/{name}.tcl");
        lsp.open_ready(
            &app,
            &format!("{setup}source {path}\nhelper 1\nhelper 1 2\n"),
        );
        assert_computed_source_arity(&mut lsp, &app, line);
        let links = lsp.document_links(&app);
        assert_eq!(links[0]["target"], lib, "{name}: {links}");
    }
}

/// tclsh 8.6.18 / 9.0.4: `helper 1 2` fails `wrong # args: should be "helper
/// x"`. The answer is the same in a file that names its Tcl version, with and
/// without a `source`, and once only when the project tier is on.
#[test]
fn a_call_into_another_file_is_checked_in_every_tcl_version() {
    for (dialect, project_tier) in [
        ("tcl", false),
        ("tcl8.6", false),
        ("tcl8.6", true),
        ("tcl9.0", false),
    ] {
        println!("{dialect}, project tier {project_tier}");
        let mut lsp = Lsp::with_config(serde_json::json!({
            "dialect": dialect,
            "features": { "crossFileResolution": project_tier },
        }));
        let root = unique_uri("tcl");
        lsp.open_ready(
            &format!("{root}/lib.tcl"),
            "proc helper {x} { return $x }\nproc {two words} {x} {}\n",
        );
        for (name, source) in [
            ("sourced", "source lib.tcl\nhelper 1\nhelper 1 2\n"),
            ("alone", "\nhelper 1\nhelper 1 2\n"),
        ] {
            let app = format!("{root}/{name}.tcl");
            lsp.open_ready(&app, source);
            assert_computed_source_arity(&mut lsp, &app, 2);
        }
        for quiet in [
            "{two words} 1\n",
            "proc helper {a b} {}\nsource lib.tcl\nproc helper {a b} {}\nhelper 1 2\n",
            "package require other\nsource lib.tcl\nhelper 1 2\n",
        ] {
            let app = unique_uri("tcl");
            lsp.open_ready(&app, quiet);
            let diags = lsp.pull_diagnostics(&app);
            assert!(!has(&diags, "E003"), "{dialect} {quiet}: {diags:?}");
            assert!(!has(&diags, "W123"), "{dialect} {quiet}: {diags:?}");
        }
    }
}

/// The link covers one piece of the path, so the word keeps its colours.
#[test]
fn each_computed_source_links_to_its_file_in_every_tcl_version() {
    let mut lsp = Lsp::tcl();
    let root = unique_uri("tcl");
    for version in ["tcl", "tcl8.4", "tcl8.6", "tcl9.0"] {
        let app = format!("{root}/{version}.tcl");
        lsp.open_ready(
            &app,
            &format!(
                "# tcl-dialect: {version}\n\
                 set dir [file dirname [info script]]\n\
                 source $dir/one.tcl\n\
                 source [file join $dir two.tcl]\n\
                 source [file join [file dirname $::argv0] three.tcl]\n\
                 source [unknown $dir]\n"
            ),
        );
        let links = lsp.document_links(&app);
        let found: Vec<_> = links
            .as_array()
            .into_iter()
            .flatten()
            .map(|link| {
                let start = &link["range"]["start"];
                (
                    link["target"].as_str().unwrap_or_default().to_owned(),
                    start["line"].as_u64(),
                    start["character"].as_u64(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [("one", 2, 11), ("two", 3, 23), ("three", 4, 42)].map(|(name, line, at)| (
                format!("{root}/{name}.tcl"),
                Some(line),
                Some(at)
            )),
            "{version}"
        );
    }
}

#[test]
fn argv0_in_a_sourced_file_refers_to_the_entry_script() {
    let mut lsp = Lsp::tcl();
    let root = unique_uri("tcl");
    let app = format!("{root}/main.tcl");
    let lib = format!("{root}/lib.tcl");
    let relay = format!("{root}/sub/relay7.tcl");
    lsp.open_ready(&lib, "proc helper {x} { return $x }\n");
    lsp.open_ready(
        &app,
        "source [file join [file dirname [info script]] sub relay1.tcl]\nhelper 1\nhelper 1 2\n",
    );
    for relay in 1..7 {
        lsp.open_ready(
            &format!("{root}/sub/relay{relay}.tcl"),
            &format!(
                "source [file join [file dirname [info script]] relay{}.tcl]\n",
                relay + 1
            ),
        );
    }
    lsp.open_ready(
        &relay,
        "source [file join [file dirname $::argv0] lib.tcl]\n",
    );
    let links = lsp.document_links(&relay);
    assert_eq!(links[0]["target"], lib, "{links}");
    assert_computed_source_arity(&mut lsp, &app, 2);
}

fn assert_computed_source_arity(lsp: &mut Lsp, uri: &str, line: u64) {
    for (surface, diags) in pushed_and_pulled(lsp, uri, |diags| has(diags, "E003")) {
        let codes: Vec<_> = positioned(&diags)
            .into_iter()
            .filter(|(code, _, _)| code == "E003" || code == "W123")
            .collect();
        assert_eq!(
            codes,
            vec![("E003".to_owned(), line, 9)],
            "[{surface}] {diags:?}"
        );
    }
}
