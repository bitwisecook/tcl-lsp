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

//! The `workspace/executeCommand` request handler.

use tcl_lsp_commands::{catalogue_queries, routing::CommandRoute, source_transforms};

use crate::{Backend, ExecuteCommandParams, jsonrpc};

impl Backend {
    pub(crate) async fn serve_execute_command(
        &self,
        params: ExecuteCommandParams,
    ) -> jsonrpc::Result<Option<serde_json::Value>> {
        let Some(route) = CommandRoute::from_name(&params.command) else {
            return Ok(None);
        };
        let arguments = &params.arguments;
        match route {
            CommandRoute::MinifyDocument => self.minify_document_command(arguments).await,
            CommandRoute::CaptureDocumentSourceContext => {
                self.capture_document_source_context_command(arguments)
                    .await
            }
            CommandRoute::ValidateDocumentSourceContext => {
                self.validate_document_source_context_command(arguments)
                    .await
            }
            CommandRoute::ValidateDocumentTransform => {
                self.validate_document_transform_command(arguments).await
            }
            CommandRoute::OptimiseDocument => self.optimise_document_command(arguments).await,
            CommandRoute::UnminifyError => Ok(source_transforms::unminify_error(arguments)),
            CommandRoute::DescribeIruleEvent => Ok(Some(
                catalogue_queries::describe_irule_event(
                    arguments,
                    crate::registry_for_dialect(&self.session.packs, "f5-irules"),
                )
                .await,
            )),
            CommandRoute::DescribeIruleCommand => {
                let registry = crate::registry_for_dialect(&self.session.packs, "f5-irules").await;
                Ok(Some(catalogue_queries::describe_irule_command(
                    arguments, &registry,
                )))
            }
            CommandRoute::ListIruleEvents => Ok(Some(catalogue_queries::list_irule_events())),
            CommandRoute::DiagramData => Ok(self.diagram_data_command(arguments).await),
            CommandRoute::XcTranslate => Ok(self.xc_translate_command(arguments).await),
            CommandRoute::XcTranslateDocument => {
                self.xc_translate_document_command(arguments).await
            }
            CommandRoute::ListRules => self.list_rules_command(arguments).await,
            CommandRoute::ExtractRule => self.extract_rule_command(arguments).await,
            CommandRoute::WriteRuleBack => self.write_rule_back_command(arguments).await,
            CommandRoute::ExtractLinkedObjects => {
                self.extract_linked_objects_command(arguments).await
            }
            CommandRoute::BigipCleanup => self.bigip_cleanup_command(arguments).await,
            CommandRoute::MinimiseDiagnostic => self.minimize_diagnostic_command(arguments).await,
            CommandRoute::RenamePartition => self.rename_partition_command(arguments).await,
            CommandRoute::ValidateDiagnosticPublication => {
                self.validate_diagnostic_publication_command(arguments)
                    .await
            }
            CommandRoute::CurrentDiagnostics => self.current_diagnostics_command(arguments).await,
            CommandRoute::ProposalDiagnostics => self.proposal_diagnostics_command(arguments).await,
            CommandRoute::GetEffectiveConfig => self.get_effective_config_command(arguments).await,
            CommandRoute::GenerateIssueReport => {
                self.generate_issue_report_command(arguments).await
            }
            CommandRoute::FixAllSafeIssues => self.fix_all_safe_issues_command(arguments).await,
            CommandRoute::ListSubcommands => {
                let dialect = self.session_dialect().await;
                let registry = crate::registry_for_dialect(&self.session.packs, &dialect).await;
                Ok(Some(catalogue_queries::list_subcommands(
                    arguments, &dialect, &registry,
                )))
            }
            CommandRoute::InsertPackageRequire => {
                self.insert_package_require_command(arguments).await
            }
            CommandRoute::ListKnownPackages => Ok(Some(catalogue_queries::list_known_packages())),
            CommandRoute::SuggestPackagesForSymbol => Ok(Some(
                catalogue_queries::suggest_packages_for_symbol(arguments),
            )),
            CommandRoute::ExportConfig => Ok(Some(self.export_config_command().await)),
            CommandRoute::ListTclInstallations => {
                Ok(Some(self.list_tcl_installations_command().await))
            }
            CommandRoute::ListDialects => Ok(Some(Self::list_dialects_command())),
            CommandRoute::SetDialect => self.set_dialect_command(arguments).await,
            CommandRoute::SetSessionDialectOverride => {
                self.set_session_dialect_override_command(arguments).await
            }
            CommandRoute::StudioSource => self.studio_source_command(arguments).await,
            CommandRoute::SetDocumentDialectOverride => {
                self.set_document_dialect_override_command(arguments).await
            }
            CommandRoute::CompilerExplorer => self.compiler_explorer_command(arguments).await,
            CommandRoute::CompilerExplorerView => {
                self.compiler_explorer_view_command(arguments).await
            }
            CommandRoute::TkPreview => self.tk_preview_command(arguments).await,
            CommandRoute::IlxReferences => Ok(self.ilx_references_command(arguments).await),
        }
    }
}
