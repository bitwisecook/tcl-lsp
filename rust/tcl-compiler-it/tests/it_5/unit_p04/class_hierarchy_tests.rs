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

//! Moved from `tcl-compiler/src/analyser/class_hierarchy/tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use std::collections::HashSet;
use tcl_compiler::analyser::class_hierarchy::*;
use tcl_compiler::analyser::mro::build_mro_map;
use tcl_compiler::analyser::mro::tcloo_linearise;
use tcl_compiler::analyser::types::ClassDef;

use tcl_compiler::analyser::types::MethodDef;
use tcl_lexer::Span;

fn span() -> Span {
    Span::new(0, 0)
}

fn cls(qname: &str, supers: &[&str], mixins: &[&str], methods: &[&str]) -> ClassDef {
    let mut cd = ClassDef {
        name: tcl_compiler::naming::key_tail(qname).to_string(),
        qualified_name: qname.to_string(),
        name_span: span(),
        body_span: span(),
        superclasses: supers.iter().map(|s| (*s).to_string()).collect(),
        mixins: mixins.iter().map(|s| (*s).to_string()).collect(),
        ..Default::default()
    };
    for m in methods {
        cd.methods.insert(
            (*m).to_string(),
            MethodDef {
                name: (*m).to_string(),
                params: Vec::new(),
                params_computed: false,
                formal_count:
                    tcl_compiler::signature_scan::formal_count::SourceFormalCount::Authored(
                        tcl_dialect::ParameterGrammar::Tcl,
                    ),
                name_span: span(),
                body_span: span(),
                kind: "method".to_string(),
                is_self_method: false,
                visibility: "public".to_string(),
                doc: String::new(),
                forward_target: None,
            },
        );
    }
    cd
}

fn map(classes: Vec<ClassDef>) -> HashMap<String, ClassDef> {
    classes
        .into_iter()
        .map(|c| (c.qualified_name.clone(), c))
        .collect()
}

/// `constructor_provider` mirrors `method_target` but over
/// `ClassDef::constructors` rather than `methods`.
///
/// Real source text `is_empty_method_body` slices into: byte 0-1 is
/// `"{}"` (an empty body), byte 2-4 is `"{x"` (`is_empty_method_body`'s
/// documented non-empty-content slice shape — the span covers the
/// opener through the last inner byte, excluding the closer).
const CTOR_SRC: &str = "{}{x}";
const EMPTY_BODY: Span = Span::new(0, 2);
const NON_EMPTY_BODY: Span = Span::new(2, 4);

/// A real (non-empty-bodied) constructor.
fn cls_with_ctor(qname: &str, supers: &[&str]) -> ClassDef {
    cls_with_ctor_body(qname, supers, NON_EMPTY_BODY)
}

fn cls_with_ctor_body(qname: &str, supers: &[&str], body_span: Span) -> ClassDef {
    let mut cd = cls(qname, supers, &[], &[]);
    cd.constructors.push(MethodDef {
        name: "<constructor>".to_string(),
        params: Vec::new(),
        params_computed: false,
        formal_count: tcl_compiler::signature_scan::formal_count::SourceFormalCount::Authored(
            tcl_dialect::ParameterGrammar::Tcl,
        ),
        name_span: span(),
        body_span,
        kind: "constructor".to_string(),
        is_self_method: false,
        visibility: "public".to_string(),
        doc: String::new(),
        forward_target: None,
    });
    cd
}

/// A class with a real (non-empty) destructor.
fn cls_with_dtor(qname: &str, supers: &[&str]) -> ClassDef {
    let mut cd = cls(qname, supers, &[], &[]);
    cd.destructor = Some(MethodDef {
        name: "<destructor>".to_string(),
        params: Vec::new(),
        params_computed: false,
        formal_count: tcl_compiler::signature_scan::formal_count::SourceFormalCount::Authored(
            tcl_dialect::ParameterGrammar::Tcl,
        ),
        name_span: span(),
        body_span: NON_EMPTY_BODY,
        kind: "destructor".to_string(),
        visibility: "public".to_string(),
        doc: String::new(),
        forward_target: None,
        is_self_method: false,
    });
    cd
}

#[test]
fn bare_superclass_links_via_unique_tail_across_namespaces() {
    crate::install_surfaces();
    // C Tcl 8.6/9.0/9.1 requires the actual import; a unique tail is not
    // a lookup owner. Analyse the exported/imported original source.
    let source = r"namespace eval ::SpiceGenTcl {
    namespace export Device
    oo::class create Device {
        method genSPICEString {} {return OK}
    }
}
rename auto_import savedPrelude
namespace import ::SpiceGenTcl::Device
oo::class create ::Core {superclass Device}
";
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let h = build_class_hierarchy(analysis.all_classes);
    assert_eq!(
        h.method_target("::Core", "genSPICEString"),
        Some("::SpiceGenTcl::Device")
    );
}

// Class-name resolution follows C Tcl's one-hop rule (current ns, then
// global), never an ancestor walk.  `resolve_from` mirrors the analyser's
// real call.
fn resolve_from(name: &str, owner: &str, keys: &[&str]) -> Option<String> {
    let key_strings: Vec<String> = keys.iter().copied().map(String::from).collect();
    let known: std::collections::HashSet<String> = key_strings.iter().cloned().collect();
    let tail_index = build_tail_index(key_strings.iter());
    resolve_class_name(name, owner, |q| known.contains(q), &tail_index)
}
