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

//! LSP code action context and responses for admitted documents.

use ls_types::{
    CodeAction, CodeActionOrCommand, DocumentChanges, OneOf,
    OptionalVersionedTextDocumentIdentifier, TextDocumentEdit, TextEdit, Uri, WorkspaceEdit,
};
use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_dialect::DialectProfile;
use tcl_ide_diagnostics::diagnostic_policy::Report;
use tcl_ide_edit::code_actions as core_code_actions;
use tcl_ide_format::formatting::DocstringStyle;
use tcl_ide_model::positions::LspRange as CoreLspRange;
use tcl_ide_names::call_resolution::{CallResolution, ProgramExports};
use tcl_lsp_session::positions::lift_lsp_range;
use tcl_registry::facts::FactView;

/// The source, diagnostics and configuration already resolved for one request.
pub struct CodeActionPlanInputs<'a> {
    pub source: &'a str,
    pub version: Option<u32>,
    pub analysis: &'a AnalysisResult,
    pub report: &'a Report,
    pub range: CoreLspRange,
    pub docstring_style: DocstringStyle,
    pub facts: FactView<'a>,
    pub program: ProgramExports<'a>,
    pub context_diagnostics: &'a [core_code_actions::ContextDiagnostic],
    pub dialect: &'static DialectProfile,
    pub bigip_config: bool,
}

/// Plan generic, diagnostic-context and dialect-specific actions in the order
/// the client receives them. The program exports resolve calls, and the report
/// supplies the findings and rewrites the editor can show.
#[must_use]
pub fn plan_code_actions(inputs: &CodeActionPlanInputs<'_>) -> Vec<tcl_ide_edit::CodeAction> {
    let CodeActionPlanInputs {
        source,
        version,
        analysis,
        report,
        range,
        docstring_style,
        facts,
        program,
        context_diagnostics,
        dialect,
        bigip_config,
    } = *inputs;
    let mut actions = core_code_actions::code_actions_in_program(
        source,
        range,
        Some(analysis),
        report,
        Some(program),
        docstring_style,
        |source, input| {
            Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, "tcl")
        },
    );
    // The analysis proves the cursor is on a command head. The editor may
    // retain an unresolved-command report that this analysis did not emit.
    actions.extend(core_code_actions::package_require_actions_in_program(
        source,
        range,
        CallResolution {
            registry: Some(facts),
            program: Some(program),
        },
        Some(analysis),
        context_diagnostics,
    ));
    actions.extend(core_code_actions::context_diagnostic_actions_in_analysis(
        source,
        analysis,
        facts,
        context_diagnostics,
    ));
    if bigip_config {
        actions.extend(tcl_ide_f5::bigip::bigip_code_actions(
            source,
            range,
            program.uri,
            version,
        ));
    }
    if dialect.is_irules()
        && let Some(action) = core_code_actions::profiles_action(source, analysis, facts)
    {
        actions.push(action);
    }
    // Pack load notices arrive in the editor's context for the pack file.
    actions.extend(tcl_ide_edit::spec_pack_quick_fixes(
        source,
        analysis,
        context_diagnostics,
    ));
    actions
}

/// Lift the editor's request-context diagnostics (the ones it currently shows)
/// into the core's [`core_code_actions::ContextDiagnostic`] shape so
/// context-driven quick-fixes can act on them even when the analyser did not
/// re-emit them.
#[must_use]
pub fn lift_context_diagnostics(
    diagnostics: &[ls_types::Diagnostic],
) -> Vec<core_code_actions::ContextDiagnostic> {
    diagnostics
        .iter()
        .filter_map(|d| {
            let code = match d.code.as_ref()? {
                ls_types::NumberOrString::String(s) => s.clone(),
                ls_types::NumberOrString::Number(n) => n.to_string(),
            };
            Some(core_code_actions::ContextDiagnostic {
                data: d.data.as_ref().and_then(|data| {
                    core_code_actions::ContextDiagnosticData::from_value(data, &code)
                }),
                code,
                message: d.message.clone(),
                range: CoreLspRange {
                    start_line: d.range.start.line,
                    start_character: d.range.start.character,
                    end_line: d.range.end.line,
                    end_character: d.range.end.character,
                },
            })
        })
        .collect()
}

/// Filter the computed actions by the client's `only` kinds and lift each into
/// an LSP [`CodeActionOrCommand`] for document `uri`.
fn lift_code_actions(
    actions: Vec<tcl_ide_edit::CodeAction>,
    uri: &Uri,
    only: Option<&[ls_types::CodeActionKind]>,
) -> Vec<CodeActionOrCommand> {
    let only: Option<Vec<String>> = only.map(|kinds| {
        kinds
            .iter()
            .map(|k| k.as_str().to_owned())
            .collect::<Vec<_>>()
    });
    actions
        .into_iter()
        .filter(|a| {
            only.as_ref().is_none_or(|wanted| {
                let k = a.kind.as_str();
                // Keep an action when its kind exactly matches a requested
                // kind, or is a *subtype* of one (`refactor.extract`
                // satisfies a `refactor` request). A requested
                // `refactor.extract` must NOT pull in a generic `refactor`
                // action — the requested kind is not a parent of the
                // action's kind in that direction (LSP CodeActionKind
                // matching is prefix-on-the-action-side only).
                wanted
                    .iter()
                    .any(|w| k == w || k.starts_with(&format!("{w}.")))
            })
        })
        .map(|a| {
            let mut changes = std::collections::HashMap::new();
            let lifted_edits: Vec<TextEdit> = a
                .edits
                .into_iter()
                .map(|e| TextEdit {
                    range: lift_lsp_range(e.range),
                    new_text: e.new_text,
                })
                .collect();
            changes.insert(uri.clone(), lifted_edits);
            let command = a.command.map(|c| action_command_to_lsp(a.title.clone(), c));
            // Surface the rendered tmsh data-group definition (the
            // extract-to-datagroup refactor) as the action's `data`
            // payload.
            let data = a
                .data_group_definition
                .map(|def| serde_json::json!({ "data_group_definition": def }));
            // A refactoring that found its subject but cannot preserve
            // behaviour is surfaced *greyed out* with its reason, rather than
            // silently omitted: LSP's `disabled.reason` is what the editor
            // shows, and without it a user cannot tell "does not apply here"
            // from "is broken".
            let disabled = a
                .disabled
                .map(|reason| ls_types::CodeActionDisabled { reason });
            CodeActionOrCommand::CodeAction(CodeAction {
                title: a.title,
                kind: Some(ls_types::CodeActionKind::new(a.kind.as_str())),
                diagnostics: None,
                edit: Some(WorkspaceEdit {
                    changes: Some(changes),
                    document_changes: None,
                    change_annotations: None,
                }),
                command,
                is_preferred: None,
                disabled,
                data,
            })
        })
        .collect()
}

/// Project legacy BIG-IP actions for a source without a versioned receipt.
#[must_use]
pub fn lift_bigip_code_actions(
    actions: Vec<tcl_ide_edit::CodeAction>,
    uri: &Uri,
    only: Option<&[ls_types::CodeActionKind]>,
) -> Vec<CodeActionOrCommand> {
    let mut lifted = lift_code_actions(actions, uri, only);
    for action in &mut lifted {
        attach_source_action_data(action, serde_json::json!({"kind": "legacy-bigip"}));
    }
    lifted
}

/// Retain edit versions for LSP clients and the original source for the
/// checked editor adapter. The caller holds source/input/provider currency.
#[must_use]
pub fn lift_versioned_code_actions(
    actions: Vec<tcl_ide_edit::CodeAction>,
    uri: &Uri,
    version: i32,
    source: &str,
    only: Option<&[ls_types::CodeActionKind]>,
) -> Vec<CodeActionOrCommand> {
    let mut lifted = lift_code_actions(actions, uri, only);
    for action in &mut lifted {
        attach_source_action_data(
            action,
            serde_json::json!({
                "kind": "versioned", "uri": uri.as_str(), "version": version, "source": source,
            }),
        );
        if let CodeActionOrCommand::CodeAction(action) = action
            && let Some(edit) = &mut action.edit
            && let Some(mut changes) = edit.changes.take()
        {
            let edits = changes.remove(uri).unwrap_or_default();
            edit.document_changes = Some(DocumentChanges::Edits(vec![TextDocumentEdit {
                text_document: OptionalVersionedTextDocumentIdentifier {
                    uri: uri.clone(),
                    version: Some(version),
                },
                edits: edits.into_iter().map(OneOf::Left).collect(),
            }]));
        }
    }
    lifted
}

fn attach_source_action_data(action: &mut CodeActionOrCommand, intent: serde_json::Value) {
    if let CodeActionOrCommand::CodeAction(action) = action {
        let data = action.data.get_or_insert_with(|| serde_json::json!({}));
        if let Some(object) = data.as_object_mut() {
            object.insert("sourceAction".to_owned(), intent);
        }
    }
}

/// Convert a core [`ActionCommand`](tcl_ide_edit::ActionCommand) into an
/// LSP [`Command`](ls_types::Command), forwarding **both**
/// argument kinds.
///
/// A given action command carries exactly one kind:
/// * integer-position commands (`tclLsp.renameSymbolAtPosition`) use `args`
///   (`[line, start, end]`), and
/// * BIG-IP / editor string commands use `string_args` —
///   `tclLsp.renamePartition` → `[uri, partition]`, `editor.action.rename`
///   → `[uri]`.
///
/// String args are emitted first, then int args. Because each command uses
/// only one kind, the concatenation yields the exact `arguments` array the
/// client expects, without this
/// conversion needing to know which kind it is handling. Forwarding
/// `string_args` here is what stops the BIG-IP rename actions from reaching
/// the editor argument-less.
fn action_command_to_lsp(title: String, c: tcl_ide_edit::ActionCommand) -> ls_types::Command {
    let mut arguments: Vec<serde_json::Value> = c
        .string_args
        .into_iter()
        .map(serde_json::Value::from)
        .collect();
    arguments.extend(c.args.into_iter().map(serde_json::Value::from));
    ls_types::Command {
        title,
        command: c.command,
        arguments: Some(arguments),
    }
}
