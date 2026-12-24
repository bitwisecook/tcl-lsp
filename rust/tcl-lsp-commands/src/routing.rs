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

//! Names and routes for `workspace/executeCommand`.

/// The handler selected by an execute-command name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandRoute {
    MinifyDocument,
    CaptureDocumentSourceContext,
    ValidateDocumentSourceContext,
    ValidateDocumentTransform,
    OptimiseDocument,
    UnminifyError,
    DescribeIruleEvent,
    DescribeIruleCommand,
    ListIruleEvents,
    DiagramData,
    XcTranslate,
    XcTranslateDocument,
    ListRules,
    ExtractRule,
    WriteRuleBack,
    ExtractLinkedObjects,
    BigipCleanup,
    MinimiseDiagnostic,
    RenamePartition,
    CurrentDiagnostics,
    ValidateDiagnosticPublication,
    ProposalDiagnostics,
    GetEffectiveConfig,
    GenerateIssueReport,
    FixAllSafeIssues,
    ListSubcommands,
    InsertPackageRequire,
    ListKnownPackages,
    SuggestPackagesForSymbol,
    ExportConfig,
    ListTclInstallations,
    ListDialects,
    SetDialect,
    SetSessionDialectOverride,
    SetDocumentDialectOverride,
    StudioSource,
    CompilerExplorer,
    CompilerExplorerView,
    TkPreview,
    IlxReferences,
}

impl CommandRoute {
    /// Resolve an exact protocol name to its handler.
    #[must_use]
    pub fn from_name(command: &str) -> Option<Self> {
        COMMANDS
            .iter()
            .find_map(|&(name, route)| (name == command).then_some(route))
    }
}

// The row order is the order exposed in initialize capabilities.
const COMMANDS: &[(&str, CommandRoute)] = &[
    ("tcl-lsp.minifyDocument", CommandRoute::MinifyDocument),
    (
        "tcl-lsp.captureDocumentSourceContext",
        CommandRoute::CaptureDocumentSourceContext,
    ),
    (
        "tcl-lsp.validateDocumentSourceContext",
        CommandRoute::ValidateDocumentSourceContext,
    ),
    (
        "tcl-lsp.validateDocumentTransform",
        CommandRoute::ValidateDocumentTransform,
    ),
    ("tcl-lsp.optimiseDocument", CommandRoute::OptimiseDocument),
    ("tcl-lsp.unminifyError", CommandRoute::UnminifyError),
    (
        "tcl-lsp.describeIruleEvent",
        CommandRoute::DescribeIruleEvent,
    ),
    (
        "tcl-lsp.describeIruleCommand",
        CommandRoute::DescribeIruleCommand,
    ),
    ("tcl-lsp.listIruleEvents", CommandRoute::ListIruleEvents),
    ("tcl-lsp.diagramData", CommandRoute::DiagramData),
    ("tcl-lsp.xcTranslate", CommandRoute::XcTranslate),
    (
        "tcl-lsp.xcTranslateDocument",
        CommandRoute::XcTranslateDocument,
    ),
    ("tcl-lsp.listRules", CommandRoute::ListRules),
    ("tcl-lsp.extractRule", CommandRoute::ExtractRule),
    ("tcl-lsp.writeRuleBack", CommandRoute::WriteRuleBack),
    (
        "tcl-lsp.extractLinkedObjects",
        CommandRoute::ExtractLinkedObjects,
    ),
    ("tcl-lsp.bigipCleanup", CommandRoute::BigipCleanup),
    (
        "tcl-lsp.minimizeDiagnostic",
        CommandRoute::MinimiseDiagnostic,
    ),
    ("tcl-lsp.renamePartition", CommandRoute::RenamePartition),
    (
        "tcl-lsp.currentDiagnostics",
        CommandRoute::CurrentDiagnostics,
    ),
    (
        "tcl-lsp.validateDiagnosticPublication",
        CommandRoute::ValidateDiagnosticPublication,
    ),
    (
        "tcl-lsp.proposalDiagnostics",
        CommandRoute::ProposalDiagnostics,
    ),
    (
        "tcl-lsp.getEffectiveConfig",
        CommandRoute::GetEffectiveConfig,
    ),
    (
        "tcl-lsp.generateIssueReport",
        CommandRoute::GenerateIssueReport,
    ),
    ("tcl-lsp.fixAllSafeIssues", CommandRoute::FixAllSafeIssues),
    ("tcl-lsp.listSubcommands", CommandRoute::ListSubcommands),
    (
        "tcl-lsp.insertPackageRequire",
        CommandRoute::InsertPackageRequire,
    ),
    ("tcl-lsp.listKnownPackages", CommandRoute::ListKnownPackages),
    (
        "tcl-lsp.suggestPackagesForSymbol",
        CommandRoute::SuggestPackagesForSymbol,
    ),
    ("tcl-lsp.exportConfig", CommandRoute::ExportConfig),
    (
        "tcl-lsp.listTclInstallations",
        CommandRoute::ListTclInstallations,
    ),
    ("tcl-lsp.listDialects", CommandRoute::ListDialects),
    ("tcl-lsp.setDialect", CommandRoute::SetDialect),
    (
        "tcl-lsp.setSessionDialectOverride",
        CommandRoute::SetSessionDialectOverride,
    ),
    (
        "tcl-lsp.setDocumentDialectOverride",
        CommandRoute::SetDocumentDialectOverride,
    ),
    ("tcl-lsp.studioSource", CommandRoute::StudioSource),
    ("tcl-lsp.compilerExplorer", CommandRoute::CompilerExplorer),
    (
        "tcl-lsp.compilerExplorerView",
        CommandRoute::CompilerExplorerView,
    ),
    ("tcl-lsp.tkPreview", CommandRoute::TkPreview),
    ("tcl-lsp.ilxReferences", CommandRoute::IlxReferences),
];

/// Command names in the order advertised by the server.
pub fn advertised_command_names() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().map(|&(name, _)| name)
}
