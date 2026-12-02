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

use super::*;

#[test]
fn irule_event_handlers_are_outline_symbols() {
    crate::install_surfaces();
    // An iRule's structure is its `when` blocks; before the registry
    // `defines_symbol` on `when`, the outline listed only the variables
    // the handlers happened to set.
    let src = concat!(
        "when HTTP_REQUEST {\n",
        "    set host [HTTP::host]\n",
        "}\n",
        "when HTTP_RESPONSE priority 500 {\n",
        "    HTTP::header insert X-Served-By $host\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["HTTP_REQUEST", "HTTP_RESPONSE"]);
    assert!(
        symbols.iter().all(|s| s.kind == SymbolKind::Event),
        "{:?}",
        flat(&symbols)
    );
}

#[test]
fn irule_event_outline_ignores_unavailable_mutators() {
    crate::install_surfaces();
    let src = concat!(
        "interp alias {} event {} when\n",
        "event HTTP_REQUEST {}\n",
        "rename when old_when\n",
        "::when CLIENT_DATA {}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    assert_eq!(
        symbols
            .iter()
            .filter(|symbol| symbol.kind == SymbolKind::Event)
            .map(|symbol| symbol.name.as_str())
            .collect::<Vec<_>>(),
        ["CLIENT_DATA"]
    );
}

#[test]
fn event_handler_range_spans_the_body_and_selects_the_event_name() {
    crate::install_surfaces();
    let src = "when HTTP_REQUEST {\n    set host [HTTP::host]\n}\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    let handler = &symbols[0];
    // Selection is the event name on line 0; the range reaches the
    // closing brace so the outline can fold (and stick) the handler.
    assert_eq!(handler.selection_range.start_line, 0);
    assert_eq!(handler.selection_range.start_character, 5);
    assert_eq!(handler.range.end_line, 2);
    assert!(range_contains(handler.range, handler.selection_range));
}

#[test]
fn variables_set_in_a_handler_nest_under_it() {
    crate::install_surfaces();
    // A `when` body is structural, not a scope, so its `set`s land in
    // the global scope alongside the handler.  They belong *under* it.
    let src = concat!(
        "set global_one 1\n",
        "when HTTP_REQUEST {\n",
        "    set inner 2\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["global_one", "HTTP_REQUEST"]);
    let handler = find(&symbols, "HTTP_REQUEST").expect("handler");
    assert_eq!(names(&handler.children), vec!["inner"]);
}

#[test]
fn invalid_nested_handler_is_not_an_outline_event() {
    crate::install_surfaces();
    // `when` is strictly top-level in iRules. Its invalid nested spelling
    // must not manufacture a second event in the outline.
    let src = concat!(
        "when CLIENT_ACCEPTED {\n",
        "    when HTTP_REQUEST {\n",
        "        set deep 1\n",
        "    }\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["CLIENT_ACCEPTED"]);
    let outer = &symbols[0];
    assert!(
        outer.children.is_empty(),
        "the invalid nested handler body is inert data"
    );
    assert!(
        outer
            .children
            .iter()
            .all(|symbol| symbol.kind != SymbolKind::Event)
    );
}

#[test]
fn irules_outline_requires_braced_declaration_bodies() {
    crate::install_surfaces();
    let symbols = document_symbols(
        "proc bare_proc {} return\n\
             proc quoted_proc {} \"return\"\n\
             proc malformed {} { return } extra\n\
             proc valid_proc {} { return }\n\
             when CLIENT_DATA bare_body\n\
             when SERVER_DATA \"quoted body\"\n\
             when HTTP_REQUEST {}",
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    );
    let all = flat(&symbols);
    assert!(
        all.contains(&("valid_proc".to_owned(), SymbolKind::Function)),
        "{all:?}"
    );
    assert!(
        all.contains(&("HTTP_REQUEST".to_owned(), SymbolKind::Event)),
        "{all:?}"
    );
    for invalid in [
        "bare_proc",
        "quoted_proc",
        "malformed",
        "CLIENT_DATA",
        "SERVER_DATA",
    ] {
        assert!(
            !all.iter().any(|(name, _)| name == invalid),
            "non-braced or malformed declaration leaked into outline: {all:?}"
        );
    }
}

#[test]
fn plain_tcl_outline_is_unchanged_by_containment_nesting() {
    crate::install_surfaces();
    // Every plain-Tcl body opens a scope, so nothing re-parents: the
    // nesting pass must leave these documents byte-identical.
    let src = concat!(
        "set top 1\n",
        "proc greet {name} {\n",
        "    set msg \"hi\"\n",
        "}\n",
        "namespace eval ns {\n",
        "    variable v 1\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["greet", "top", "ns"]);
    // `msg` is proc-local, so it is not an outline symbol at all — and
    // `greet` must not swallow `top` or `ns`, which sit outside it.
    assert_eq!(
        names(&find(&symbols, "greet").unwrap().children),
        [] as [&str; 0]
    );
    assert_eq!(names(&find(&symbols, "ns").unwrap().children), vec!["v"]);
}

#[test]
fn dynamic_event_name_is_not_an_outline_symbol() {
    crate::install_surfaces();
    // `when $evt { … }` has no statically-known event; the definer walk
    // skips a non-constant name rather than listing `$evt`.
    let src = "set evt HTTP_REQUEST\nwhen $evt {\n    set x 1\n}\n";
    let all = flat(&document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile(),
    ));
    assert!(
        !all.iter().any(|(name, _)| name.contains('$')),
        "dynamic event name leaked into the outline: {all:?}"
    );
}

/// Definitions closing on the document's final line, in all four shapes:
/// LF and CRLF, each with and without a final newline.  The class fixture
/// keeps the reported module's structure — a top-level `oo::class
/// create` with a superclass, an instance variable, a constructor, and
/// methods — under invented names.
#[test]
fn symbol_ranges_stay_inside_the_document_when_definitions_end_at_eof() {
    crate::install_surfaces();
    let sources: [(&str, &str); 3] = [
        (
            "class",
            concat!(
                "oo::class create Widget {\n",
                "    superclass WidgetBase\n",
                "    variable label\n",
                "    constructor {text} {\n",
                "        set label $text\n",
                "    }\n",
                "    method render {} {\n",
                "        puts \"widget $label\"\n",
                "    }\n",
                "}",
            ),
        ),
        ("proc", "proc demo {} {\n    set x 1\n    set y 2\n}"),
        (
            "namespace",
            "namespace eval ns {\n    proc a {} {\n        set x 1\n    }\n}",
        ),
    ];
    for (kind, base) in sources {
        for (eol, source) in [
            ("lf", base.to_owned()),
            ("crlf", base.replace('\n', "\r\n")),
        ] {
            assert_symbol_ranges_in_bounds(
                &source,
                &format!("{kind} at EOF, {eol}, no trailing newline"),
            );
            assert_symbol_ranges_in_bounds(
                &format!("{source}\n"),
                &format!("{kind} at EOF, {eol}, trailing newline"),
            );
        }
    }
}

// Namespace-resolved proc homing.

#[test]
fn tp_a_qualified_proc_written_outside_its_namespace_block_nests_under_it() {
    crate::install_surfaces();
    // TP — the nico-robert/pix shape reduced: the
    // `namespace eval` blocks have already closed when the qualified
    // `proc` is written, yet tclsh puts it at `::pix::svg::parse` and
    // this LSP's own hover / definition / references all say so, so the
    // outline must not place it at top level.
    let src = concat!(
        "namespace eval ::pix {\n",
        "    namespace eval svg {\n",
        "    }\n",
        "}\n",
        "proc pix::svg::parse {a} {\n",
        "    return $a\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["::pix"], "{symbols:#?}");
    let svg = find(&symbols, "svg").expect("svg namespace node");
    assert_eq!(
        names(&svg.children),
        vec!["parse"],
        "the proc must nest under `pix > svg`: {symbols:#?}",
    );
}

#[test]
fn tn_a_proc_written_inside_its_namespace_block_still_nests_lexically() {
    crate::install_surfaces();
    // TN — the ordinary case must be untouched: lexical and semantic
    // home agree, so nothing moves.
    let src = "namespace eval ::a {\n    proc caller {} {\n        return 1\n    }\n}\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let a = find(&symbols, "::a").expect("namespace node");
    assert_eq!(names(&a.children), vec!["caller"], "{symbols:#?}");
}

#[test]
fn tn_an_unqualified_top_level_proc_stays_at_top_level() {
    crate::install_surfaces();
    // TN — a plain `proc greet` homes to `::`, which is the scope it was
    // written in, so it is not re-homed anywhere.
    let src = "proc greet {} { return 1 }\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["greet"], "{symbols:#?}");
}

#[test]
fn fp_a_qualified_proc_whose_namespace_is_never_opened_stays_where_written() {
    crate::install_surfaces();
    // FP guard — re-homing must never invent a namespace node. With no
    // `namespace eval ::nowhere` in the document there is nothing to
    // nest under, so the symbol keeps its written position.
    let src = "proc nowhere::helper {} { return 1 }\n";
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert_eq!(names(&symbols), vec!["helper"], "{symbols:#?}");
}

#[test]
fn fp_a_proc_nested_in_another_procs_body_is_never_re_homed() {
    crate::install_surfaces();
    // FP guard — a `proc` written inside another proc's body belongs
    // under that proc in the outline, whatever its qualified name
    // spells: that is where the reader finds it.
    let src = concat!(
        "namespace eval ::ns {\n}\n",
        "proc outer {} {\n",
        "    proc ns::inner {} { return 1 }\n",
        "}\n",
    );
    let symbols = document_symbols(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let outer = find(&symbols, "outer").expect("outer proc node");
    assert_eq!(names(&outer.children), vec!["inner"], "{symbols:#?}");
}
