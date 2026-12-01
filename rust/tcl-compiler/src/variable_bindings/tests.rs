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

fn original_trace_inputs(
    profile: &str,
    prefix: &[u8],
    label: &[u8],
) -> (ResolveContext, OriginalVariableInvocation) {
    original_trace_subject_inputs(profile, b"v", prefix, label)
}

fn original_trace_subject_inputs(
    profile: &str,
    subject: &[u8],
    prefix: &[u8],
    label: &[u8],
) -> (ResolveContext, OriginalVariableInvocation) {
    use crate::signature_scan::scope::SignatureSourceNameInput;
    use tcl_names::word::SignatureSourceNameKey;
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::of_dialect_name(Some(profile)).unwrap(),
    );
    let policy = dialect.authored_name_policy().unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let mut source = label.to_vec();
    source.extend_from_slice(b"\ntrace add variable {");
    source.extend_from_slice(subject);
    source.extend_from_slice(b"} read {");
    source.extend_from_slice(prefix);
    source.push(b'}');
    let image = tcl_lexer::SourceImage::native(source);
    let plan = tcl_lexer::native_script_words_in(
        image.clone(),
        tcl_lexer::Span::new(0, u32::try_from(image.len()).unwrap()),
        config,
    )
    .unwrap();
    let inputs = plan
        .commands
        .last()
        .unwrap()
        .words
        .iter()
        .skip(1)
        .map(|word| {
            Some(SignatureSourceNameInput::OriginalWord(
                SignatureSourceNameKey::from_original_native_word(
                    word,
                    tcl_syntax::word_rules::WordValueRules::from_config(&config),
                    policy,
                )
                .unwrap(),
            ))
        })
        .collect();
    let mut state = ResolveContext::for_function("::p");
    state.invocation_dialect = Some(dialect);
    state.execution_name_policy = Some(tcl_syntax::naming::ExecutionNamePolicy::NativeRecipe(
        policy,
    ));
    let root = tcl_names::namespace::SourceNamespaceKey::authored("::");
    state.retain_namespace_world(root.clone(), [root], Some(policy.recipe()));
    (
        state,
        OriginalVariableInvocation::from_original_inputs(inputs, Vec::new()),
    )
}

#[test]
fn original_variable_trace_copy_cannot_reset_the_complete_lineage_bound() {
    use crate::signature_scan::scope::{SignatureSourceNameInput, SignatureSourceNameValue};
    let (context, operands) = original_trace_inputs("tcl8.6", b"watch", b"# original");
    let mut input = operands.input(4, &context).unwrap().clone();
    let mut copied = 0;
    while let Some(value) = SignatureSourceNameValue::copied_variable_trace_prefix(&input, &context)
    {
        input = SignatureSourceNameInput::OriginalValue(value);
        copied += 1;
        assert!(input.original_word_key().is_none());
        assert!(copied < crate::command_binding::original_name_value::MAX_ORIGINS);
    }
    assert_eq!(
        copied + 1,
        crate::command_binding::original_name_value::MAX_ORIGINS
    );
    assert!(input.is_current(&context));
}

use super::*;

#[test]
fn actual_namespace_activation_contributes_to_numeric_frame_depth() {
    let global = ResolveContext::for_function("::top");
    let namespace = global.enter_called_frame(
        &tcl_names::variable::VariableExecutionFrame::NamespaceActivation {
            namespace: "::N".to_owned(),
            identity: "namespace-eval@1".to_owned(),
        },
    );
    let procedure =
        namespace.enter_called_frame(&tcl_names::variable::VariableExecutionFrame::Procedure {
            namespace: "::N".to_owned(),
            identity: "call@1".to_owned(),
        });
    assert!(
        procedure
            .selected_frame_context(FrameLevel::Absolute(1))
            .unwrap()
            .namespace_scope()
    );
    assert!(
        procedure
            .selected_frame_context(FrameLevel::Relative(2))
            .unwrap()
            .global_frame()
    );
    assert!(
        procedure
            .selected_frame_context(FrameLevel::Absolute(3))
            .is_none()
    );
}
