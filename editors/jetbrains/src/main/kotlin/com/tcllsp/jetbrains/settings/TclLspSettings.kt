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

package com.tcllsp.jetbrains.settings

import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.components.PersistentStateComponent
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.State
import com.intellij.openapi.components.Storage
import com.intellij.util.xmlb.XmlSerializerUtil

internal fun signatureHelpDisabledCommandsOverride(
    inheritFromIni: Boolean,
    editorValue: String,
): String? = if (inheritFromIni) null else editorValue

internal enum class CacheLimit(val key: String, val label: String) {
    PENDING_ROWS("maxPendingRows", "Pending cache rows"),
    BUILDS("maxBuilds", "Cached server builds"),
    WORKSPACE_DATABASES("maxWorkspaceDatabases", "Workspace databases"),
    WORKSPACE_SIZE("maxWorkspaceMib", "Workspace cache size (MiB)"),
    LIBRARY_DATABASES("maxLibraryDatabases", "Library databases"),
    LIBRARY_SIZE("maxLibraryMib", "Library cache size (MiB)"),
    ARTIFACT_DATABASES("maxArtifactDatabases", "Compiled artifact databases"),
    ARTIFACT_SIZE("maxArtifactMib", "Compiled artifact cache size (MiB)"),
}

/** The values `tclLsp.sourceEncoding` takes, as the server's `declarable()` names them. */
internal val SOURCE_ENCODINGS = listOf(
    "auto", "utf-8", "iso8859-1", "ascii", "cp1250", "cp1251", "cp1252", "cp1253", "cp1254",
    "cp1255", "cp1256", "cp1257", "cp1258", "cp437", "cp737", "cp775", "cp850", "cp852",
    "cp855", "cp857", "cp860", "cp861", "cp862", "cp863", "cp865", "cp866", "cp869", "cp874",
    "iso8859-10", "iso8859-13", "iso8859-14", "iso8859-15", "iso8859-16", "iso8859-2",
    "iso8859-3", "iso8859-4", "iso8859-5", "iso8859-6", "iso8859-7", "iso8859-8", "iso8859-9",
    "koi8-r", "koi8-u", "macCentEuro", "macCroatian", "macCyrillic", "macGreek", "macIceland",
    "macRoman", "macRomania", "macThai", "macTurkish", "macUkraine",
)

@Service
@State(name = "TclLspSettings", storages = [Storage("TclLspSettings.xml")])
class TclLspSettings : PersistentStateComponent<TclLspSettings> {

    // General

    // Kept only so XML deserialization of previously saved settings does not
    // fail; the bundled native server is launched directly, so no Python
    // interpreter is discovered or used.
    var pythonPath: String = "auto"
    var serverPath: String = ""
    var dialect: String = DEFAULT_DIALECT
    var extraCommands: String = ""  // comma-separated
    var libraryPaths: String = ""   // comma-separated
    var sourceEncoding: String = SOURCE_ENCODINGS.first()
    // null means this editor layer inherits config.ini; an explicit empty
    // string clears a previously configured editor override.
    var signatureHelpDisabledCommands: String? = null  // comma-separated built-ins

    // Feature toggles

    var featureHover: Boolean = true
    var featureCompletion: Boolean = true
    var featureDiagnostics: Boolean = true
    // Kept only so XML deserialization of previously saved settings does not
    // fail; not sent to the server.
    var featureFormatting: Boolean = true
    var featureSemanticTokens: Boolean = true
    var featureCodeActions: Boolean = true
    var featureDefinition: Boolean = true
    var featureReferences: Boolean = true
    var featureDocumentSymbols: Boolean = true
    var featureFolding: Boolean = true
    var featureRename: Boolean = true
    var featureSignatureHelp: Boolean = true
    var featureWorkspaceSymbols: Boolean = true
    var featureInlayTypeHints: Boolean = false
    var featureInlayParameterHints: Boolean = false
    var featureCallHierarchy: Boolean = true
    var featureDocumentLinks: Boolean = true
    var featureSelectionRange: Boolean = true
    // See editors/vscode/package.json for matching defaults.
    var featureDocumentHighlight: Boolean = true
    var featureCodeLens: Boolean = true
    var featureWorkspaceFileOps: Boolean = true
    var featureWillSaveWaitUntil: Boolean = false
    var featureImplementation: Boolean = true
    var featureTypeDefinition: Boolean = true
    var featureDeclaration: Boolean = true
    var featureLinkedEditingRange: Boolean = true

    // Formatting

    var formattingIndentSize: Int = 4
    var formattingIndentStyle: String = "spaces"
    var formattingContinuationIndent: Int = 4
    var formattingBraceStyle: String = "k_and_r"
    var formattingSpaceBetweenBraces: Boolean = true
    var formattingEnforceBracedVariables: Boolean = false
    var formattingEnforceBracedExpr: Boolean = false
    var formattingMaxLineLength: Int = 120
    var formattingGoalLineLength: Int = 100
    var formattingExpandSingleLineBodies: Boolean = false
    var formattingMinBodyCommandsForExpansion: Int = 2
    var formattingSpaceAfterCommentHash: Boolean = true
    var formattingTrimTrailingWhitespace: Boolean = true
    var formattingAlignCommentsToCode: Boolean = true
    var formattingReplaceSemicolonsWithNewlines: Boolean = true
    var formattingBlankLinesBetweenProcs: Int = 1
    var formattingBlankLinesBetweenBlocks: Int = 1
    var formattingMaxConsecutiveBlankLines: Int = 2
    var formattingLineEnding: String = "auto"
    var formattingEnsureFinalNewline: Boolean = true
    var formattingAlignment: String = "collapse"
    var formattingAlignmentMinRows: Int = 2
    var formattingAlignmentMajority: Int = 50
    var formattingAlignmentMaxGap: Int = 4
    var formattingAlignmentMaxWiden: Int = 20
    var formattingAlignmentNumberRows: Int = 4
    var formattingAlignmentNumbers: String = "auto"
    var formattingAlignmentHeadings: Boolean = true
    var formattingAlignmentComments: Boolean = true
    var formattingAlignmentContinuations: Boolean = true
    var formattingDocstringStyle: String = "none"
    var formattingDocstringTagStyle: String = "doxygen"
    var formattingDocstringDecoration: Boolean = false
    var formattingDocstringDecorationChar: String = "."
    var formattingDocstringDecorationWidth: Int = 70

    // @generated:diagnostic-vars:begin
    var diagnosticE001: Boolean = true
    var diagnosticE002: Boolean = true
    var diagnosticE003: Boolean = true
    var diagnosticE005: Boolean = true
    var diagnosticE006: Boolean = true
    var diagnosticE200: Boolean = true
    var diagnosticE208: Boolean = true
    var diagnosticE209: Boolean = true
    var diagnosticW001: Boolean = true
    var diagnosticW002: Boolean = true
    var diagnosticW003: Boolean = true
    var diagnosticW004: Boolean = true
    var diagnosticW100: Boolean = true
    var diagnosticW104: Boolean = true
    var diagnosticW105: Boolean = true
    var diagnosticW106: Boolean = true
    var diagnosticW107: Boolean = true
    var diagnosticW108: Boolean = true
    var diagnosticW109: Boolean = true
    var diagnosticW110: Boolean = true
    var diagnosticW111: Boolean = true
    var diagnosticW112: Boolean = true
    var diagnosticW113: Boolean = true
    var diagnosticW114: Boolean = true
    var diagnosticW115: Boolean = true
    var diagnosticW116: Boolean = true
    var diagnosticW117: Boolean = true
    var diagnosticW118: Boolean = true
    var diagnosticW120: Boolean = true
    var diagnosticW121: Boolean = true
    var diagnosticW124: Boolean = true
    var diagnosticW125: Boolean = true
    var diagnosticW126: Boolean = true
    var diagnosticW127: Boolean = true
    var diagnosticW128: Boolean = true
    var diagnosticW129: Boolean = true
    var diagnosticW135: Boolean = true
    var diagnosticW136: Boolean = true
    var diagnosticW137: Boolean = true
    var diagnosticW138: Boolean = true
    var diagnosticW139: Boolean = true
    var diagnosticW140: Boolean = true
    var diagnosticW141: Boolean = true
    var diagnosticW142: Boolean = true
    var diagnosticW143: Boolean = true
    var diagnosticW144: Boolean = true
    var diagnosticW145: Boolean = true
    var diagnosticW146: Boolean = true
    var diagnosticW147: Boolean = true
    var diagnosticW148: Boolean = true
    var diagnosticW149: Boolean = true
    var diagnosticW150: Boolean = true
    var diagnosticW151: Boolean = true
    var diagnosticW152: Boolean = true
    var diagnosticW153: Boolean = true
    var diagnosticW159: Boolean = true
    var diagnosticW160: Boolean = true
    var diagnosticW161: Boolean = true
    var diagnosticW162: Boolean = true
    var diagnosticW200: Boolean = true
    var diagnosticW201: Boolean = true
    var diagnosticW202: Boolean = true
    var diagnosticW230: Boolean = true
    var diagnosticW231: Boolean = true
    var diagnosticW232: Boolean = true
    var diagnosticW233: Boolean = true
    var diagnosticW234: Boolean = true
    var diagnosticW240: Boolean = true
    var diagnosticW241: Boolean = true
    var diagnosticW250: Boolean = true
    var diagnosticW308: Boolean = true
    var diagnosticW314: Boolean = true
    var diagnosticW315: Boolean = true
    var diagnosticW316: Boolean = true
    var diagnosticW317: Boolean = true
    var diagnosticW318: Boolean = true
    var diagnosticW320: Boolean = true
    var diagnosticW210: Boolean = true
    var diagnosticW211: Boolean = true
    var diagnosticW212: Boolean = true
    var diagnosticW213: Boolean = true
    var diagnosticW214: Boolean = true
    var diagnosticW215: Boolean = true
    var diagnosticW216: Boolean = true
    var diagnosticW217: Boolean = true
    var diagnosticW218: Boolean = true
    var diagnosticW220: Boolean = true
    var diagnosticW101: Boolean = true
    var diagnosticW102: Boolean = true
    var diagnosticW103: Boolean = true
    var diagnosticW300: Boolean = true
    var diagnosticW301: Boolean = true
    var diagnosticW302: Boolean = true
    var diagnosticW303: Boolean = true
    var diagnosticW304: Boolean = true
    var diagnosticW305: Boolean = true
    var diagnosticW306: Boolean = true
    var diagnosticW307: Boolean = true
    var diagnosticW309: Boolean = true
    var diagnosticW313: Boolean = true
    var diagnosticH300: Boolean = true
    var diagnosticH301: Boolean = true
    var diagnosticI230: Boolean = true
    var diagnosticI231: Boolean = true
    var diagnosticW123: Boolean = true
    var diagnosticW242: Boolean = false
    var diagnosticW319: Boolean = true
    var diagnosticS100: Boolean = true
    var diagnosticS101: Boolean = true
    var diagnosticS102: Boolean = true
    var diagnosticS103: Boolean = true
    var diagnosticS110: Boolean = true
    var diagnosticT100: Boolean = true
    var diagnosticT101: Boolean = true
    var diagnosticT102: Boolean = true
    var diagnosticT104: Boolean = true
    var diagnosticT105: Boolean = true
    var diagnosticIRULE1001: Boolean = true
    var diagnosticIRULE1002: Boolean = true
    var diagnosticIRULE1003: Boolean = true
    var diagnosticIRULE1004: Boolean = true
    var diagnosticIRULE1005: Boolean = true
    var diagnosticIRULE1006: Boolean = true
    var diagnosticIRULE1007: Boolean = true
    var diagnosticIRULE1008: Boolean = true
    var diagnosticIRULE1201: Boolean = true
    var diagnosticIRULE1202: Boolean = true
    var diagnosticIRULE2001: Boolean = true
    var diagnosticIRULE2002: Boolean = true
    var diagnosticIRULE2003: Boolean = true
    var diagnosticIRULE2004: Boolean = true
    var diagnosticIRULE2101: Boolean = true
    var diagnosticIRULE2102: Boolean = false
    var diagnosticIRULE2201: Boolean = true
    var diagnosticIRULE5001: Boolean = true
    var diagnosticIRULE5002: Boolean = true
    var diagnosticIRULE5004: Boolean = true
    var diagnosticIRULE5005: Boolean = true
    var diagnosticIRULE5006: Boolean = true
    var diagnosticIRULE5007: Boolean = true
    var diagnosticIRULE2005: Boolean = true
    var diagnosticIRULE3001: Boolean = true
    var diagnosticIRULE3002: Boolean = true
    var diagnosticIRULE3003: Boolean = true
    var diagnosticIRULE3004: Boolean = true
    var diagnosticIRULE3101: Boolean = true
    var diagnosticIRULE3102: Boolean = true
    var diagnosticIRULE4001: Boolean = true
    var diagnosticIRULE4002: Boolean = true
    var diagnosticIRULE4003: Boolean = true
    var diagnosticIRULE4004: Boolean = true
    var diagnosticIRULE4005: Boolean = true
    var diagnosticIRULE4006: Boolean = true
    var diagnosticBIGIP6001: Boolean = true
    var diagnosticBIGIP6002: Boolean = true
    var diagnosticBIGIP6003: Boolean = true
    var diagnosticBIGIP6004: Boolean = true
    var diagnosticBIGIP6005: Boolean = true
    var diagnosticBIGIP6006: Boolean = true
    var diagnosticBIGIP6007: Boolean = true
    var diagnosticBIGIP6008: Boolean = true
    var diagnosticBIGIP6009: Boolean = true
    var diagnosticBIGIP6010: Boolean = true
    var diagnosticBIGIP6011: Boolean = true
    var diagnosticBIGIP6012: Boolean = true
    var diagnosticBIGIP6013: Boolean = true
    var diagnosticBIGIP6014: Boolean = true
    var diagnosticBIGIP6038: Boolean = true
    var diagnosticBIGIP6039: Boolean = true
    var diagnosticBIGIP6040: Boolean = true
    var diagnosticBIGIP6041: Boolean = true
    var diagnosticBIGIP6042: Boolean = true
    var diagnosticBIGIP6043: Boolean = true
    var diagnosticBIGIP6044: Boolean = true
    var diagnosticBIGIP6045: Boolean = true
    var diagnosticBIGIP6046: Boolean = true
    var diagnosticBIGIP6047: Boolean = true
    var diagnosticIAPP7001: Boolean = true
    var diagnosticIAPP7002: Boolean = true
    var diagnosticIAPP7003: Boolean = true
    var diagnosticXC100: Boolean = true
    var diagnosticXC101: Boolean = true
    var diagnosticXC102: Boolean = true
    var diagnosticXC103: Boolean = true
    var diagnosticXC105: Boolean = true
    var diagnosticXC106: Boolean = true
    var diagnosticXC107: Boolean = true
    var diagnosticXC200: Boolean = true
    var diagnosticXC201: Boolean = true
    var diagnosticXC203: Boolean = true
    var diagnosticXC250: Boolean = true
    var diagnosticXC300: Boolean = true
    var diagnosticXC301: Boolean = true
    var diagnosticSSLIC1001: Boolean = true
    var diagnosticSSLIC1002: Boolean = true
    var diagnosticSSLIC1003: Boolean = true
    var diagnosticSSLIC1004: Boolean = true
    var diagnosticSSLIC1005: Boolean = true
    var diagnosticSSLIC1006: Boolean = true
    var diagnosticSSLIC1007: Boolean = true
    var diagnosticSSLIC1008: Boolean = true
    var diagnosticSSLIC1009: Boolean = true
    var diagnosticSSLIC1010: Boolean = true
    var diagnosticSSLIC1011: Boolean = true
    var diagnosticSSLIC1012: Boolean = true
    var diagnosticSSLIC1101: Boolean = true
    var diagnosticSSLIC1102: Boolean = true
    var diagnosticSSLIC1103: Boolean = true
    // @generated:diagnostic-vars:end

    // Style

    var styleLineLength: Int = 120

    // Workspace scan

    // Most on-disk Tcl files the server's start-up workspace scan indexes,
    // across every workspace folder (issue #2021). Open files are always
    // analysed regardless.
    var workspaceScanMaxFiles: Int = 2000
    var workspaceScanPersistIndex: Boolean? = null
    var workspaceScanCacheLimits: Map<String, Int> = emptyMap()

    // @generated:optimiser-vars:begin
    var optimiserEnabled: Boolean = true
    var optimiserProfile: String = "readability"
    var optimiserO100: Boolean? = null
    var optimiserO101: Boolean? = null
    var optimiserO102: Boolean? = null
    var optimiserO103: Boolean? = null
    var optimiserO104: Boolean? = null
    var optimiserO105: Boolean? = null
    var optimiserO106: Boolean? = null
    var optimiserO107: Boolean? = null
    var optimiserO108: Boolean? = null
    var optimiserO109: Boolean? = null
    var optimiserO110: Boolean? = null
    var optimiserO111: Boolean? = null
    var optimiserO112: Boolean? = null
    var optimiserO113: Boolean? = null
    var optimiserO114: Boolean? = null
    var optimiserO115: Boolean? = null
    var optimiserO116: Boolean? = null
    var optimiserO117: Boolean? = null
    var optimiserO118: Boolean? = null
    var optimiserO119: Boolean? = null
    var optimiserO120: Boolean? = null
    var optimiserO121: Boolean? = null
    var optimiserO122: Boolean? = null
    var optimiserO123: Boolean? = null
    var optimiserO124: Boolean? = null
    var optimiserO125: Boolean? = null
    var optimiserO126: Boolean? = null
    var optimiserO127: Boolean? = null
    var optimiserO128: Boolean? = null
    var optimiserO129: Boolean? = null
    var optimiserO130: Boolean? = null
    // @generated:optimiser-vars:end

    // Shimmer

    var shimmerEnabled: Boolean = true

    // XC Diagnostics

    var xcDiagnosticsEnabled: Boolean = false

    // Runtime Validation

    var runtimeValidationEnabled: Boolean = false
    var runtimeValidationAdapter: String = "auto"
    var runtimeValidationTclshPath: String = ""
    var runtimeValidationTimeoutMs: Int = 5000

    // AI

    var aiEnabled: Boolean = false
    var aiExtraPrompts: String = ""  // JSON array stored as string

    // Diagnostic patterns

    var diagnosticsGenericVariablePatterns: String = ""  // newline-separated regexes
    var diagnosticsExclude: String = ""  // newline-separated file globs

    override fun getState(): TclLspSettings = this

    override fun loadState(state: TclLspSettings) {
        XmlSerializerUtil.copyBean(state, this)
    }

    /**
     * Build the settings map matching the `tclLsp` configuration namespace
     * expected by the language server's `workspace/didChangeConfiguration`.
     */
    fun toServerSettings(): Map<String, Any?> {
        val extraCmds = extraCommands.split(",")
            .map { it.trim() }
            .filter { it.isNotEmpty() }
        val libPaths = libraryPaths.split(",")
            .map { it.trim() }
            .filter { it.isNotEmpty() }
        val settings = mutableMapOf<String, Any?>(
            "dialect" to dialect,
            "extraCommands" to extraCmds,
            "libraryPaths" to libPaths,
            "sourceEncoding" to sourceEncoding,
            "features" to mapOf(
                "hover" to featureHover,
                "completion" to featureCompletion,
                "diagnostics" to featureDiagnostics,
                "semanticTokens" to featureSemanticTokens,
                "codeActions" to featureCodeActions,
                "definition" to featureDefinition,
                "references" to featureReferences,
                "documentSymbols" to featureDocumentSymbols,
                "folding" to featureFolding,
                "rename" to featureRename,
                "signatureHelp" to featureSignatureHelp,
                "workspaceSymbols" to featureWorkspaceSymbols,
                "inlayTypeHints" to featureInlayTypeHints,
                "inlayParameterHints" to featureInlayParameterHints,
                "callHierarchy" to featureCallHierarchy,
                "documentLinks" to featureDocumentLinks,
                "selectionRange" to featureSelectionRange,
                "documentHighlight" to featureDocumentHighlight,
                "codeLens" to featureCodeLens,
                "workspaceFileOps" to featureWorkspaceFileOps,
                "implementation" to featureImplementation,
                "typeDefinition" to featureTypeDefinition,
                "declaration" to featureDeclaration,
                "linkedEditingRange" to featureLinkedEditingRange,
            ),
            "formatting" to mapOf(
                "indentSize" to formattingIndentSize,
                "indentStyle" to formattingIndentStyle,
                "continuationIndent" to formattingContinuationIndent,
                "braceStyle" to formattingBraceStyle,
                "spaceBetweenBraces" to formattingSpaceBetweenBraces,
                "enforceBracedVariables" to formattingEnforceBracedVariables,
                "enforceBracedExpr" to formattingEnforceBracedExpr,
                "maxLineLength" to formattingMaxLineLength,
                "goalLineLength" to formattingGoalLineLength,
                "expandSingleLineBodies" to formattingExpandSingleLineBodies,
                "minBodyCommandsForExpansion" to formattingMinBodyCommandsForExpansion,
                "spaceAfterCommentHash" to formattingSpaceAfterCommentHash,
                "trimTrailingWhitespace" to formattingTrimTrailingWhitespace,
                "alignCommentsToCode" to formattingAlignCommentsToCode,
                "replaceSemicolonsWithNewlines" to formattingReplaceSemicolonsWithNewlines,
                "blankLinesBetweenProcs" to formattingBlankLinesBetweenProcs,
                "blankLinesBetweenBlocks" to formattingBlankLinesBetweenBlocks,
                "maxConsecutiveBlankLines" to formattingMaxConsecutiveBlankLines,
                "lineEnding" to formattingLineEnding,
                "ensureFinalNewline" to formattingEnsureFinalNewline,
                "alignment" to formattingAlignment,
                "alignmentMinRows" to formattingAlignmentMinRows,
                "alignmentMajority" to formattingAlignmentMajority,
                "alignmentMaxGap" to formattingAlignmentMaxGap,
                "alignmentMaxWiden" to formattingAlignmentMaxWiden,
                "alignmentNumberRows" to formattingAlignmentNumberRows,
                "alignmentNumbers" to formattingAlignmentNumbers,
                "alignmentHeadings" to formattingAlignmentHeadings,
                "alignmentComments" to formattingAlignmentComments,
                "alignmentContinuations" to formattingAlignmentContinuations,
                "docstringStyle" to formattingDocstringStyle,
                "docstringTagStyle" to formattingDocstringTagStyle,
                "docstringDecoration" to formattingDocstringDecoration,
                "docstringDecorationChar" to formattingDocstringDecorationChar,
                "docstringDecorationWidth" to formattingDocstringDecorationWidth,
            ),
            "diagnostics" to mapOf(
                // @generated:diagnostic-map:begin
                "E001" to diagnosticE001,
                "E002" to diagnosticE002,
                "E003" to diagnosticE003,
                "E005" to diagnosticE005,
                "E006" to diagnosticE006,
                "E200" to diagnosticE200,
                "E208" to diagnosticE208,
                "E209" to diagnosticE209,
                "W001" to diagnosticW001,
                "W002" to diagnosticW002,
                "W003" to diagnosticW003,
                "W004" to diagnosticW004,
                "W100" to diagnosticW100,
                "W104" to diagnosticW104,
                "W105" to diagnosticW105,
                "W106" to diagnosticW106,
                "W107" to diagnosticW107,
                "W108" to diagnosticW108,
                "W109" to diagnosticW109,
                "W110" to diagnosticW110,
                "W111" to diagnosticW111,
                "W112" to diagnosticW112,
                "W113" to diagnosticW113,
                "W114" to diagnosticW114,
                "W115" to diagnosticW115,
                "W116" to diagnosticW116,
                "W117" to diagnosticW117,
                "W118" to diagnosticW118,
                "W120" to diagnosticW120,
                "W121" to diagnosticW121,
                "W124" to diagnosticW124,
                "W125" to diagnosticW125,
                "W126" to diagnosticW126,
                "W127" to diagnosticW127,
                "W128" to diagnosticW128,
                "W129" to diagnosticW129,
                "W135" to diagnosticW135,
                "W136" to diagnosticW136,
                "W137" to diagnosticW137,
                "W138" to diagnosticW138,
                "W139" to diagnosticW139,
                "W140" to diagnosticW140,
                "W141" to diagnosticW141,
                "W142" to diagnosticW142,
                "W143" to diagnosticW143,
                "W144" to diagnosticW144,
                "W145" to diagnosticW145,
                "W146" to diagnosticW146,
                "W147" to diagnosticW147,
                "W148" to diagnosticW148,
                "W149" to diagnosticW149,
                "W150" to diagnosticW150,
                "W151" to diagnosticW151,
                "W152" to diagnosticW152,
                "W153" to diagnosticW153,
                "W159" to diagnosticW159,
                "W160" to diagnosticW160,
                "W161" to diagnosticW161,
                "W162" to diagnosticW162,
                "W200" to diagnosticW200,
                "W201" to diagnosticW201,
                "W202" to diagnosticW202,
                "W230" to diagnosticW230,
                "W231" to diagnosticW231,
                "W232" to diagnosticW232,
                "W233" to diagnosticW233,
                "W234" to diagnosticW234,
                "W240" to diagnosticW240,
                "W241" to diagnosticW241,
                "W250" to diagnosticW250,
                "W308" to diagnosticW308,
                "W314" to diagnosticW314,
                "W315" to diagnosticW315,
                "W316" to diagnosticW316,
                "W317" to diagnosticW317,
                "W318" to diagnosticW318,
                "W320" to diagnosticW320,
                "W210" to diagnosticW210,
                "W211" to diagnosticW211,
                "W212" to diagnosticW212,
                "W213" to diagnosticW213,
                "W214" to diagnosticW214,
                "W215" to diagnosticW215,
                "W216" to diagnosticW216,
                "W217" to diagnosticW217,
                "W218" to diagnosticW218,
                "W220" to diagnosticW220,
                "W101" to diagnosticW101,
                "W102" to diagnosticW102,
                "W103" to diagnosticW103,
                "W300" to diagnosticW300,
                "W301" to diagnosticW301,
                "W302" to diagnosticW302,
                "W303" to diagnosticW303,
                "W304" to diagnosticW304,
                "W305" to diagnosticW305,
                "W306" to diagnosticW306,
                "W307" to diagnosticW307,
                "W309" to diagnosticW309,
                "W313" to diagnosticW313,
                "H300" to diagnosticH300,
                "H301" to diagnosticH301,
                "I230" to diagnosticI230,
                "I231" to diagnosticI231,
                "W123" to diagnosticW123,
                "W242" to diagnosticW242,
                "W319" to diagnosticW319,
                "S100" to diagnosticS100,
                "S101" to diagnosticS101,
                "S102" to diagnosticS102,
                "S103" to diagnosticS103,
                "S110" to diagnosticS110,
                "T100" to diagnosticT100,
                "T101" to diagnosticT101,
                "T102" to diagnosticT102,
                "T104" to diagnosticT104,
                "T105" to diagnosticT105,
                "IRULE1001" to diagnosticIRULE1001,
                "IRULE1002" to diagnosticIRULE1002,
                "IRULE1003" to diagnosticIRULE1003,
                "IRULE1004" to diagnosticIRULE1004,
                "IRULE1005" to diagnosticIRULE1005,
                "IRULE1006" to diagnosticIRULE1006,
                "IRULE1007" to diagnosticIRULE1007,
                "IRULE1008" to diagnosticIRULE1008,
                "IRULE1201" to diagnosticIRULE1201,
                "IRULE1202" to diagnosticIRULE1202,
                "IRULE2001" to diagnosticIRULE2001,
                "IRULE2002" to diagnosticIRULE2002,
                "IRULE2003" to diagnosticIRULE2003,
                "IRULE2004" to diagnosticIRULE2004,
                "IRULE2101" to diagnosticIRULE2101,
                "IRULE2102" to diagnosticIRULE2102,
                "IRULE2201" to diagnosticIRULE2201,
                "IRULE5001" to diagnosticIRULE5001,
                "IRULE5002" to diagnosticIRULE5002,
                "IRULE5004" to diagnosticIRULE5004,
                "IRULE5005" to diagnosticIRULE5005,
                "IRULE5006" to diagnosticIRULE5006,
                "IRULE5007" to diagnosticIRULE5007,
                "IRULE2005" to diagnosticIRULE2005,
                "IRULE3001" to diagnosticIRULE3001,
                "IRULE3002" to diagnosticIRULE3002,
                "IRULE3003" to diagnosticIRULE3003,
                "IRULE3004" to diagnosticIRULE3004,
                "IRULE3101" to diagnosticIRULE3101,
                "IRULE3102" to diagnosticIRULE3102,
                "IRULE4001" to diagnosticIRULE4001,
                "IRULE4002" to diagnosticIRULE4002,
                "IRULE4003" to diagnosticIRULE4003,
                "IRULE4004" to diagnosticIRULE4004,
                "IRULE4005" to diagnosticIRULE4005,
                "IRULE4006" to diagnosticIRULE4006,
                "BIGIP6001" to diagnosticBIGIP6001,
                "BIGIP6002" to diagnosticBIGIP6002,
                "BIGIP6003" to diagnosticBIGIP6003,
                "BIGIP6004" to diagnosticBIGIP6004,
                "BIGIP6005" to diagnosticBIGIP6005,
                "BIGIP6006" to diagnosticBIGIP6006,
                "BIGIP6007" to diagnosticBIGIP6007,
                "BIGIP6008" to diagnosticBIGIP6008,
                "BIGIP6009" to diagnosticBIGIP6009,
                "BIGIP6010" to diagnosticBIGIP6010,
                "BIGIP6011" to diagnosticBIGIP6011,
                "BIGIP6012" to diagnosticBIGIP6012,
                "BIGIP6013" to diagnosticBIGIP6013,
                "BIGIP6014" to diagnosticBIGIP6014,
                "BIGIP6038" to diagnosticBIGIP6038,
                "BIGIP6039" to diagnosticBIGIP6039,
                "BIGIP6040" to diagnosticBIGIP6040,
                "BIGIP6041" to diagnosticBIGIP6041,
                "BIGIP6042" to diagnosticBIGIP6042,
                "BIGIP6043" to diagnosticBIGIP6043,
                "BIGIP6044" to diagnosticBIGIP6044,
                "BIGIP6045" to diagnosticBIGIP6045,
                "BIGIP6046" to diagnosticBIGIP6046,
                "BIGIP6047" to diagnosticBIGIP6047,
                "IAPP7001" to diagnosticIAPP7001,
                "IAPP7002" to diagnosticIAPP7002,
                "IAPP7003" to diagnosticIAPP7003,
                "XC100" to diagnosticXC100,
                "XC101" to diagnosticXC101,
                "XC102" to diagnosticXC102,
                "XC103" to diagnosticXC103,
                "XC105" to diagnosticXC105,
                "XC106" to diagnosticXC106,
                "XC107" to diagnosticXC107,
                "XC200" to diagnosticXC200,
                "XC201" to diagnosticXC201,
                "XC203" to diagnosticXC203,
                "XC250" to diagnosticXC250,
                "XC300" to diagnosticXC300,
                "XC301" to diagnosticXC301,
                "SSLIC1001" to diagnosticSSLIC1001,
                "SSLIC1002" to diagnosticSSLIC1002,
                "SSLIC1003" to diagnosticSSLIC1003,
                "SSLIC1004" to diagnosticSSLIC1004,
                "SSLIC1005" to diagnosticSSLIC1005,
                "SSLIC1006" to diagnosticSSLIC1006,
                "SSLIC1007" to diagnosticSSLIC1007,
                "SSLIC1008" to diagnosticSSLIC1008,
                "SSLIC1009" to diagnosticSSLIC1009,
                "SSLIC1010" to diagnosticSSLIC1010,
                "SSLIC1011" to diagnosticSSLIC1011,
                "SSLIC1012" to diagnosticSSLIC1012,
                "SSLIC1101" to diagnosticSSLIC1101,
                "SSLIC1102" to diagnosticSSLIC1102,
                "SSLIC1103" to diagnosticSSLIC1103,
                // @generated:diagnostic-map:end
            ).let { map ->
                val patterns = diagnosticsGenericVariablePatterns
                    .split("\n").filter { it.isNotBlank() }
                if (patterns.isNotEmpty()) map + ("genericVariablePatterns" to patterns) else map
            }.let { map ->
                // Omitted when empty for the same reason as the patterns above:
                // an explicit empty list would *replace* an exclude list set at
                // another layer (global config file, project .tcl-lsp.ini).
                val globs = diagnosticsExclude
                    .split("\n").map { it.trim() }.filter { it.isNotEmpty() }
                if (globs.isNotEmpty()) map + ("exclude" to globs) else map
            },
            "style" to mapOf(
                "lineLength" to styleLineLength,
            ),
            "workspaceScan" to buildMap<String, Any> {
                put("maxFiles", workspaceScanMaxFiles)
                workspaceScanPersistIndex?.let { put("persistIndex", it) }
                val limits = workspaceScanCacheLimits.filterValues { it > 0 }
                if (limits.isNotEmpty()) put("cacheLimits", limits)
            },
            "optimiser" to mapOf(
                // @generated:optimiser-map:begin
                "enabled" to optimiserEnabled,
                "profile" to optimiserProfile,
                "O100" to optimiserO100,
                "O101" to optimiserO101,
                "O102" to optimiserO102,
                "O103" to optimiserO103,
                "O104" to optimiserO104,
                "O105" to optimiserO105,
                "O106" to optimiserO106,
                "O107" to optimiserO107,
                "O108" to optimiserO108,
                "O109" to optimiserO109,
                "O110" to optimiserO110,
                "O111" to optimiserO111,
                "O112" to optimiserO112,
                "O113" to optimiserO113,
                "O114" to optimiserO114,
                "O115" to optimiserO115,
                "O116" to optimiserO116,
                "O117" to optimiserO117,
                "O118" to optimiserO118,
                "O119" to optimiserO119,
                "O120" to optimiserO120,
                "O121" to optimiserO121,
                "O122" to optimiserO122,
                "O123" to optimiserO123,
                "O124" to optimiserO124,
                "O125" to optimiserO125,
                "O126" to optimiserO126,
                "O127" to optimiserO127,
                "O128" to optimiserO128,
                "O129" to optimiserO129,
                "O130" to optimiserO130,
                // @generated:optimiser-map:end
            ),
            "shimmer" to mapOf(
                "enabled" to shimmerEnabled,
            ),
            "xcDiagnostics" to mapOf(
                "enabled" to xcDiagnosticsEnabled,
            ),
            "runtimeValidation" to mapOf(
                "enabled" to runtimeValidationEnabled,
                "adapter" to runtimeValidationAdapter,
                "tclshPath" to runtimeValidationTclshPath,
                "timeoutMs" to runtimeValidationTimeoutMs,
            ),
            "ai" to mapOf(
                "enabled" to aiEnabled,
                "extraPrompts" to aiExtraPrompts,
            ),
        )
        signatureHelpDisabledCommands?.let { configured ->
            val disabledSignatures = configured.split(",")
                .map { it.trim() }
                .filter { it.isNotEmpty() }
            settings["signatureHelp"] = mapOf("disabledCommands" to disabledSignatures)
        }
        return settings
    }

    companion object {
        @JvmStatic
        fun getInstance(): TclLspSettings =
            ApplicationManager.getApplication().getService(TclLspSettings::class.java)

        // @generated:dialect-options:begin
        const val DEFAULT_DIALECT = "tcl8.6"
        val DIALECT_OPTIONS = listOf(
            "bpf" to "BPF",
            "expect" to "Expect",
            "f5-bigip" to "F5 BIG-IP",
            "f5-iapps" to "F5 iApps",
            "f5-irules" to "F5 iRules",
            "f5-tmsh" to "F5 tmsh Scripts",
            "jim" to "Jim Tcl",
            "spectcl" to "SpecTcl",
            "sslictcl" to "SslicTcl",
            "tcl8.4" to "Tcl 8.4",
            "tcl8.5" to "Tcl 8.5",
            "tcl8.6" to "Tcl 8.6",
            "tcl9.0" to "Tcl 9.0",
            "tcl9.1" to "Tcl 9.1",
            "cadence-eda-tcl" to "Cadence Genus / Innovus / Xcelium",
            "intel-quartus-eda-tcl" to "Intel Quartus Prime",
            "mentor-eda-tcl" to "Siemens Questa / ModelSim",
            "microchip-libero-eda-tcl" to "Microchip Libero SoC",
            "synopsys-eda-tcl" to "Synopsys DC / PrimeTime / ICC2 / Formality",
            "tk" to "Tk",
            "xilinx-eda-tcl" to "Xilinx Vivado",
        )
        // @generated:dialect-options:end
    }
}
