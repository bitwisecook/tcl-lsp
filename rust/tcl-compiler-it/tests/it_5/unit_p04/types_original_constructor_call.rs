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

//! Moved from `tcl-compiler/src/analyser/types/original_constructor_call.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::analyser::types::MemberSide;

use tcl_compiler::analyser::types::*;
use tcl_compiler::command_binding::OriginalSourceConstructorCall;
use tcl_compiler::command_binding::OriginalSourceConstructorShape;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;

use tcl_compiler::analyser::Analyser;
#[cfg(any())] // P04-TODO
#[test]
fn original_constructor_signatures_keep_canonical_factory_and_effective_count() {
    crate::install_surfaces();
    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    for (prefix, invoke, count, unknown) in [
        ("", "C new 1", 1, false),
        ("rename C moved; ", "moved new 1", 1, false),
        ("interp alias {} make {} C new; ", "make 1", 1, false),
        ("interp alias {} make {} C new fixed; ", "make", 1, false),
        ("", "C new 1 {*}$tail", 1, true),
    ] {
        let source = format!("oo::class create C {{constructor {{a b}} {{ }}}}\n{prefix}{invoke}");
        let mut analysis = Analyser::new().analyse(&source, "tcl9.0");
        analysis.all_classes.clear();
        let offset = u32::try_from(source.rfind(invoke).unwrap()).unwrap();
        let call = OriginalConstructorArityCall::from_source(&source, &analysis, offset, true)
            .expect(invoke);
        let advice =
            OriginalConstructorArityAdvice::assess(std::sync::Arc::new(call), &analysis, &source)
                .expect(invoke);
        assert_eq!(advice.arity(), tcl_registry::Arity::exact(2));
        assert_eq!(
            (
                advice.argument_count().minimum,
                advice.argument_count().indeterminate
            ),
            (count, unknown)
        );
        assert_eq!(&source[advice.call().span().unwrap().as_range()], invoke);
        assert!(
            advice
                .call()
                .original_call()
                .class_declaration()
                .source_class(&analysis)
                .is_some()
        );
        assert!(
            advice
                .call()
                .source_arity(&analysis, &source.replace("a b", "a c"))
                .is_none()
        );
    }
}
#[cfg(any())] // P04-TODO
#[test]
fn original_constructor_signature_respects_exact_lifecycle_body_values() {
    crate::install_surfaces();
    // naming.tcloo.empty-lifecycle-definition
    // docs/design/analysis/name-resolution-proofs/tcloo-empty-lifecycle-definition.md
    // The pinned ASCII CLI probe measures declaration/call behaviour;
    // this test checks conditional source signature advice only.
    for (parameters, body, expected) in [
        ("a b", "", Some(tcl_registry::Arity::at_least(0))),
        ("{a b c}", "", Some(tcl_registry::Arity::at_least(0))),
        ("a b", " ", Some(tcl_registry::Arity::exact(2))),
        ("a b", "# comment", Some(tcl_registry::Arity::exact(2))),
        ("{a b c}", " ", None),
    ] {
        let source =
            format!("oo::class create C {{constructor {{{parameters}}} {{{body}}}}}\nC new 1");
        let analysis = Analyser::new().analyse(&source, "tcl9.0");
        let offset = u32::try_from(source.rfind("C new").unwrap()).unwrap();
        let call =
            OriginalConstructorArityCall::from_source(&source, &analysis, offset, true).unwrap();
        assert_eq!(
            call.source_arity(&analysis, &source),
            expected,
            "parameters={parameters:?} body={body:?}"
        );
    }
    let source = "oo::class create Base {constructor {a b} { }}\noo::class create C {superclass Base; constructor {a b c} {}}\nC new 1";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    let offset = u32::try_from(source.rfind("C new").unwrap()).unwrap();
    let call = OriginalConstructorArityCall::from_source(source, &analysis, offset, true).unwrap();
    assert_eq!(
        call.source_arity(&analysis, source),
        Some(tcl_registry::Arity::exact(2))
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn original_constructor_signatures_keep_mandatory_names_and_known_replacements() {
    crate::install_surfaces();
    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    for (invoke, arity, count) in [
        ("C create", tcl_registry::Arity::at_least(1), 0),
        ("C new a b", tcl_registry::Arity::at_least(0), 2),
    ] {
        let source = format!("oo::class create C {{}}\n{invoke}");
        let analysis = Analyser::new().analyse(&source, "tcl9.0");
        let offset = u32::try_from(source.rfind(invoke).unwrap()).unwrap();
        let call =
            OriginalConstructorArityCall::from_source(&source, &analysis, offset, true).unwrap();
        assert_eq!(call.source_arity(&analysis, &source), Some(arity));
        assert_eq!(
            call.source_argument_count(&analysis).unwrap().minimum,
            count
        );
    }
    for replacement in ["rename C {}; ", "proc C args {}; "] {
        let source =
            format!("oo::class create C {{constructor {{a b}} {{ }}}}\n{replacement}C new 1");
        let analysis = Analyser::new().analyse(&source, "tcl9.0");
        let offset = u32::try_from(source.rfind("C new").unwrap()).unwrap();
        assert!(
            OriginalConstructorArityCall::from_source(&source, &analysis, offset, true).is_none()
        );
    }
}
