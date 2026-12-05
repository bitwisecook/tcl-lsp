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

//! Moved from `tcl-compiler/src/signature_scan/vendor_name.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_dialect::model::bigip_execution_context::BigIpExecutionContext;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_syntax::naming::VendorSourceNameAuthority;
use tcl_syntax::naming::VendorSourceNamePolicy;
use tcl_syntax::naming::VendorSourceNamePurpose;

/// `expr` evaluates a command substitution inside a quoted operand of a
/// braced expression, so it is a source command like a bare one.
///
/// tclsh 8.4.20 and 9.0.4 print `ran yes` for
/// `proc class args {puts -nonewline "ran "; return 1};
/// if {"[class a]"} {puts yes}`.
#[test]
fn a_command_in_a_quoted_expression_operand_is_a_source_command() {
    crate::install_surfaces();
    for (source, head) in [
        (
            "when HTTP_REQUEST {\n  if {\"[class match ignored equals /Common/inert_dg]\"} { set inert 1 }\n}\n",
            "class",
        ),
        (
            "when HTTP_REQUEST {\n  if {[class match ignored equals /Common/inert_dg]} { set inert 1 }\n}\n",
            "class",
        ),
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "f5-irules");
        let at = u32::try_from(source.find(head).unwrap()).unwrap();
        assert!(
            analysis
                .original_vendor_source_names()
                .any(|occurrence| occurrence
                    .original_words()
                    .first()
                    .is_some_and(|word| word.span().start() == at)),
            "{source}"
        );
    }
}

#[test]
// Implementation contract: naming.vendor.original-source-context-input
// docs/design/analysis/name-resolution-proofs/vendor-original-source-context-input.md
fn original_vendor_words_keep_context_units_and_unknown_producers_separate() {
    crate::install_surfaces();
    // A quoted word performs the escape; a brace group would not (tclsh
    // 8.4.20 to 9.1.0 define `proc {p\uD800}` under a nine-character name).
    let source = "proc \"p\\uD800\" {arg} {return $arg}\npackage require \"pkg\\uD800\"\nsource \"file\\uD800\"\nset \"v\\uD800\" 1";
    for (profile, context) in [
        ("f5-irules", BigIpExecutionContext::TmmIRule),
        ("f5-iapps", BigIpExecutionContext::IAppImplementation),
        ("f5-tmsh", BigIpExecutionContext::TmshCliScript),
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, profile);
        assert!(analysis.has_original_vendor_source_names(), "{profile}");
        assert!(
            !analysis.allows_lexical_declaration_advice(),
            "{profile}: owned vendor input cannot fall back"
        );
        let image = SourceImage::document(source);
        let mut opaque = 0;
        let mut literal = 0;
        for occurrence in analysis.original_vendor_source_names() {
            let input = occurrence.name_input();
            assert_eq!(input.policy().context(), context);
            assert_eq!(
                input.policy().authority(),
                VendorSourceNameAuthority::AuthoredContext
            );
            assert_eq!(input.source_image(), &image);
            assert!(
                analysis
                    .original_vendor_source_name_in_source(
                        &image,
                        input.lexer_config(),
                        input.span()
                    )
                    .is_some()
            );
            let content = input.original_word().content_span().unwrap();
            let raw = &image.bytes()[content.as_range()];
            if raw.contains(&b'\\') {
                opaque += 1;
                assert!(
                    input
                        .literal_units(VendorSourceNamePurpose::ProcedureName)
                        .is_none()
                );
            } else if input
                .literal_units(VendorSourceNamePurpose::CommandHead)
                .is_some()
            {
                literal += 1;
            }
            assert!(
                analysis
                    .original_vendor_source_name_in_source(
                        &SourceImage::document(&format!("{source}\n# changed")),
                        input.lexer_config(),
                        input.span()
                    )
                    .is_none()
            );
        }
        assert!(
            opaque >= 4,
            "{profile}: original escaped names remain owned"
        );
        assert!(literal >= 4, "{profile}: supported source literals");
        assert!(
            analysis.original_variable_symbols.is_empty(),
            "source policy does not issue storage symbols"
        );
    }
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.4");
    assert!(!analysis.has_original_vendor_source_names());
}

#[test]
// Implementation contract: naming.vendor.original-source-context-input
// docs/design/analysis/name-resolution-proofs/vendor-original-source-context-input.md
fn explicit_vendor_context_does_not_rewrite_grammar_or_attest_a_build() {
    crate::install_surfaces();
    let environment = tcl_registry::model::ingress::resolve_environment("f5-iapps");
    let config = LexerConfig::from_grammar(environment.grammar());
    let policy = VendorSourceNamePolicy::authored(BigIpExecutionContext::ICallScript).unwrap();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        tcl_registry::model::ingress::context_for_profile(environment.unit_profile()),
        config,
    )
    .with_vendor_source_policy(policy);
    let analysis = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse("proc p {arg} {return $arg}", "presentation-only");
    assert!(analysis.has_original_vendor_source_names());
    assert!(
        analysis
            .original_vendor_source_names()
            .all(|occurrence| occurrence.name_input().policy() == policy
                && occurrence.name_input().lexer_config() == config)
    );
}
