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

//! Moved from `tcl-compiler/src/signature_scan/vendor_variable.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::signature_scan::vendor_variable::*;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_registry::resolved_invocation::VariableReceiverOperandForm;
use tcl_syntax::naming::VendorSourceNamePurpose;

fn assert_vendor_advice_survives_report_maps(
    analysis: &mut tcl_diagnostics::analyser::AnalysisResult,
    source: &str,
    config: LexerConfig,
    offset: u32,
) {
    assert_eq!(
        analysis.original_variable_symbols,
        [] as [tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence; 0]
    );
    let saved: Vec<_> = analysis
        .original_vendor_variable_advice()
        .cloned()
        .collect();
    analysis.all_variables.clear();
    analysis.global_scope.variables.clear();
    assert_eq!(
        analysis
            .original_vendor_variable_advice()
            .cloned()
            .collect::<Vec<_>>(),
        saved
    );
    assert!(
        analysis
            .original_vendor_variable_body_in_source(
                &SourceImage::document(&format!("{source}# changed")),
                config,
                offset,
            )
            .is_none()
    );
}

#[test]
// Implementation contract: naming.vendor.original-source-context-input
// docs/design/analysis/name-resolution-proofs/vendor-original-source-context-input.md
fn vendor_variable_advice_preserves_selected_body_and_formal_source_owners() {
    crate::install_surfaces();
    // A quoted word performs the escape; a brace group would not (tclsh
    // 8.4.20 to 9.1.0: `set {v\uD800} 1; info vars v*` lists `{v\uD800}`).
    let source = "proc p {argument {optional DEFAULT} args} {set local 1; set \"v\\uD800\" 2; return $argument}\n";
    for profile in ["f5-irules", "f5-iapps", "f5-tmsh"] {
        let mut analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, profile);
        let image = SourceImage::document(source);
        let config = analysis.body_lexer_config.unwrap();
        let offset = u32::try_from(source.find("set local").unwrap()).unwrap();
        let body = analysis
            .original_vendor_variable_body_in_source(&image, config, offset)
            .expect(profile)
            .clone();
        assert_eq!(body.kind(), VendorSourceVariableBodyKind::Procedure);
        assert_eq!(
            analysis.original_vendor_variable_body_in_source(&image, config, body.span().end()),
            Some(&body),
            "the cursor before the authentic closing brace remains inside its source body"
        );
        assert!(
            analysis
                .original_vendor_variable_body_in_source(&image, config, body.span().end() + 1,)
                .is_none(),
            "the cursor after that closer has left the body"
        );
        assert_eq!(
            body.parameters()
                .unwrap()
                .name_input()
                .literal_units(VendorSourceNamePurpose::FormalList,),
            Some(b"argument {optional DEFAULT} args".as_slice())
        );
        let advice: Vec<_> = analysis.original_vendor_variable_advice().collect();
        for (ordinal, name) in [b"argument".as_slice(), b"optional", b"args"]
            .into_iter()
            .enumerate()
        {
            let formal = advice
                .iter()
                .find(|advice| advice.literal_units() == Some(name))
                .expect(profile);
            let VendorSourceVariableNameInput::Formal { extent, .. } = formal.input() else {
                panic!("{profile}: original list child required");
            };
            assert_eq!(extent.ordinal, ordinal);
            assert_eq!(extent.has_default, ordinal == 1);
            assert_eq!(extent.is_rest, ordinal == 2);
            assert_eq!(formal.home(), Some(&body));
            assert_eq!(image.bytes().get(formal.span().as_range()), Some(name));
        }
        let local = advice
            .iter()
            .find(|advice| advice.literal_units() == Some(b"local"))
            .expect(profile);
        assert_eq!(local.home(), Some(&body));
        assert_eq!(local.metadata().context(), body.metadata().context());
        assert_eq!(local.metadata().registry(), body.metadata().registry());
        assert_eq!(
            body.metadata().original_words(),
            body.body_input().original_words()
        );
        assert_eq!(
            vendor_variable_source_reference(local).as_deref(),
            Some("${local}")
        );
        assert_eq!(
            local.receiver_form(),
            Some(VariableReceiverOperandForm::Combined)
        );
        let opaque = advice
            .iter()
            .find(|advice| {
                matches!(advice.input(),
            VendorSourceVariableNameInput::Written(original)
                if original.name_input().original_word().bytes() == b"\"v\\uD800\"")
            })
            .expect("unsupported name remains owned");
        assert!(opaque.literal_units().is_none());
        assert!(vendor_variable_source_reference(opaque).is_none());
        assert!(!opaque.is_source_root());
        assert_vendor_advice_survives_report_maps(&mut analysis, source, config, offset);
    }
}

#[test]
// Implementation contract: naming.vendor.original-source-context-input
// docs/design/analysis/name-resolution-proofs/vendor-original-source-context-input.md
fn vendor_event_and_root_source_advice_do_not_select_runtime_domains() {
    crate::install_surfaces();
    let source = "when RULE_INIT {set static::shared 1}\nwhen HTTP_REQUEST {set local 2}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "f5-irules");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    for name in [b"static::shared".as_slice(), b"local"] {
        let advice = analysis
            .original_vendor_variable_advice()
            .find(|advice| advice.literal_units() == Some(name))
            .expect("event variable advice");
        assert_eq!(
            advice.home().unwrap().kind(),
            VendorSourceVariableBodyKind::Event
        );
        if name == b"static::shared" {
            assert!(
                vendor_variable_source_reference(advice).is_none(),
                "no namespace partition donation"
            );
        }
        assert!(!advice.is_source_root());
        assert!(
            analysis
                .original_vendor_variable_body_in_source(&image, config, advice.span().start())
                .is_some()
        );
    }
    assert_eq!(
        analysis.original_variable_symbols,
        [] as [tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence; 0]
    );
    for profile in ["f5-iapps", "f5-tmsh"] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse("set root 1", profile);
        let advice = analysis
            .original_vendor_variable_advice()
            .next()
            .expect(profile);
        assert_eq!(advice.literal_units(), Some(b"root".as_slice()));
        assert!(advice.is_source_root());
        assert!(advice.home().is_none());
    }
    let source = "proc p {n\\uD800} {return}";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "f5-iapps");
    let config = analysis.body_lexer_config.unwrap();
    let body = analysis
        .original_vendor_variable_body_in_source(
            &SourceImage::document(source),
            config,
            u32::try_from(source.find("return").unwrap()).unwrap(),
        )
        .unwrap();
    assert!(
        body.parameters().is_some(),
        "unsupported ParamList stays owned"
    );
    assert!(
        analysis
            .original_vendor_variable_advice()
            .all(|advice| !matches!(advice.input(), VendorSourceVariableNameInput::Formal { .. }))
    );
}

#[test]
// Implementation contract: naming.vendor.original-source-context-input
// docs/design/analysis/name-resolution-proofs/vendor-original-source-context-input.md
fn vendor_variable_advice_retains_actual_keyed_context_and_rejects_foreign_roles() {
    use tcl_dialect::model::bigip_execution_context::BigIpExecutionContext;
    crate::install_surfaces();
    let environment = tcl_registry::model::ingress::resolve_environment("f5-irules");
    let keyed = tcl_registry::model::KeyedVersions {
        bigip: Some(tcl_dialect::model::Version::parse("17.1.0").unwrap()),
        ..Default::default()
    };
    let context = environment
        .context_registry(&keyed, 0)
        .expect("authored keyed hosted context is available");
    let config = LexerConfig::from_grammar(environment.grammar());
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        context.clone(),
        config,
    );
    let analysis = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse("when HTTP_REQUEST {set local 1}", "presentation-only");
    let advice = analysis
        .original_vendor_variable_advice()
        .find(|advice| advice.literal_units() == Some(b"local".as_slice()))
        .unwrap();
    let axis = tcl_dialect::model::VersionAxisId::package("f5-irules-cmds");
    assert_eq!(
        advice.metadata().context().floors.primary(&axis),
        keyed.bigip.as_ref()
    );
    assert_eq!(
        advice.metadata().registry(),
        &context.commands().snapshot().semantic_key()
    );
    let explicit = tcl_model::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        context,
        config,
    )
    .with_vendor_source_policy(
        tcl_syntax::naming::VendorSourceNamePolicy::authored(BigIpExecutionContext::ICallScript)
            .unwrap(),
    );
    let analysis = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(explicit)
        .analyse("proc p {arg} {set local 1}", "presentation-only");
    assert!(analysis.has_original_vendor_source_names());
    assert!(
        analysis.original_vendor_variable_advice().next().is_none(),
        "a source policy cannot manufacture a different ContextRegistry"
    );
}
