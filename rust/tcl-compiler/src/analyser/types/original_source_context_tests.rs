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

//! Whole editing-input correspondence at the shared source boundary.

use crate::analyser::{Analyser, ResolvedAnalysisInput};
use tcl_lexer::SourceImage;

#[test]
fn original_hosted_source_input_keeps_catalogue_naming_and_storage_separate() {
    // Implementation contract: naming.vendor.original-source-context-input
    // docs/design/analysis/name-resolution-proofs/vendor-original-source-context-input.md
    for environment in ["f5-irules", "f5-iapps", "f5-tmsh"] {
        let source = "if 1 { puts baseline }";
        let analysis = Analyser::new().analyse(source, environment);
        let input = analysis.resolved_input.as_ref().unwrap();
        let context = input.context_registry();
        assert!(input.has_hosted_source_name_context(), "{environment}");
        let realm = crate::realm::document_vendor_realm_with_resolved_input(source, input, None);
        let invocation = realm.invocation_at_source("if", 0);
        assert!(
            invocation.variable_context.execution_name_policy.is_none(),
            "{environment}"
        );
        assert!(
            invocation
                .variable_context
                .hosted_execution_context
                .is_none(),
            "{environment}"
        );
        let child_offset = u32::try_from(source.find("puts").unwrap()).unwrap();
        let child = analysis
            .original_vendor_source_names()
            .find(|occurrence| occurrence.site().offset == child_offset)
            .unwrap();
        assert!(child.body_origin().is_some(), "{environment}");
        let (metadata, _) =
            crate::registry_invocation::source_structure::selected_vendor_registry_words_at(
                source,
                &analysis,
                child_offset,
            )
            .unwrap();
        assert_eq!(metadata.shape().command(), "puts");
        assert!(metadata.matches_registry(context.commands()));
        let image = SourceImage::document(source);
        let config = input.lexer_config();
        assert!(analysis.matches_original_source_image(&image, config));
        let mut changed = analysis.clone();
        let foreign = crate::environment_ingress::resolve_environment("tcl8.6");
        changed.resolved_input = Some(ResolvedAnalysisInput::new(
            foreign.analyser_profile(),
            foreign.unit_profile(),
            tcl_registry::model::ingress::context_for_profile(foreign.analyser_profile()),
            config,
        ));
        assert!(!changed.matches_original_source_image(&image, config));
        assert!(
            crate::registry_invocation::source_structure::selected_vendor_registry_words_at(
                source,
                &changed,
                child_offset,
            )
            .is_none()
        );
        assert!(
            crate::registry_invocation::source_structure::selected_vendor_registry_words_at(
                "if 1 { puts changed }",
                &analysis,
                child_offset,
            )
            .is_none()
        );
        let mut changed_config = analysis.clone();
        let mut altered = config;
        altered.leading_bom = match config.leading_bom {
            tcl_lexer::LeadingBom::Content => tcl_lexer::LeadingBom::Skip,
            tcl_lexer::LeadingBom::Skip => tcl_lexer::LeadingBom::Content,
        };
        changed_config.body_lexer_config = Some(altered);
        assert!(
            crate::registry_invocation::source_structure::selected_vendor_registry_words_at(
                source,
                &changed_config,
                child_offset,
            )
            .is_none()
        );
    }

    assert_independent_icall_source_context();
}

fn assert_independent_icall_source_context() {
    // An independently selected iCall source context can coexist with a
    // C-compatible parser without lending C names or runtime storage.
    let environment = crate::environment_ingress::resolve_environment("tcl8.6");
    let profile = environment.analyser_profile();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = ResolvedAnalysisInput::new(profile, environment.unit_profile(), context, config)
        .with_vendor_source_policy(
            tcl_syntax::naming::VendorSourceNamePolicy::authored(
                tcl_registry::f5::BigIpExecutionContext::ICallScript,
            )
            .unwrap(),
        );
    let realm =
        crate::realm::document_vendor_realm_with_resolved_input("set text value", &input, None);
    let invocation = realm.invocation_at_source("set", 0);
    assert!(invocation.variable_context.execution_name_policy.is_none());
    assert!(
        invocation
            .variable_context
            .hosted_execution_context
            .is_none()
    );
    let native = crate::realm::document_realm_bindings_with_config(
        "set text value",
        config,
        input.context_registry().commands(),
    );
    assert!(
        native
            .invocation_at_source("set", 0)
            .variable_context
            .execution_name_policy
            .is_some()
    );
}
