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

//! The `tclLsp.features.*` toggles: every key the server gates a provider on,
//! and what each resolves to when no configuration layer sets it.
//!
//! The server's `FeatureToggles` reads these, and `cargo xtask
//! gen-vscode-package` writes them into the VS Code extension, so the default a
//! client falls back to for an unset toggle is the server's.

// registry-axis-ok(file): irreducible — `tclLsp.features.*` keys name LSP
// providers, not Tcl commands; `definition` and `rename` coincide with
// registry words by spelling only; until never

/// Every feature key, in the order `getEffectiveConfig` reports them.
pub const KEYS: &[&str] = &[
    "hover",
    "completion",
    "diagnostics",
    "semanticTokens",
    "codeActions",
    "definition",
    "references",
    "documentSymbols",
    "folding",
    "rename",
    "signatureHelp",
    "workspaceSymbols",
    // Inlay hints are two independently toggled families: inferred-type hints
    // and parameter-name hints. Both default off. The server accepts the
    // legacy `inlayHints` key as an alias for `inlayTypeHints`.
    "inlayTypeHints",
    "inlayParameterHints",
    "callHierarchy",
    "documentLinks",
    "selectionRange",
    "documentHighlight",
    "codeLens",
    "workspaceFileOps",
    "implementation",
    "typeDefinition",
    "declaration",
    // On: the editor decides when to ask (VS Code only while
    // `editor.linkedEditing` is on, or on Start Linked Editing), and the
    // server answers whenever it is asked.
    "linkedEditingRange",
    // Opt-in XC100-301 translatability diagnostics for `f5-irules`
    // documents.
    "xcDiagnostics",
    // Opt-in cross-file resolution: cross-file W120/W123 suppression and
    // cross-file E002/E003 arity, for every dialect. Separate from
    // `xcDiagnostics`, which gates only the F5 migration lints.
    "crossFileResolution",
];

/// The keys that default off (opt-in) rather than on.
pub const DEFAULT_OFF: &[&str] = &[
    "inlayTypeHints",
    "inlayParameterHints",
    "xcDiagnostics",
    "crossFileResolution",
];

/// What `feature` resolves to when no layer sets it: off for a
/// [`DEFAULT_OFF`] key, on otherwise.
#[must_use]
pub fn default_enabled(feature: &str) -> bool {
    !DEFAULT_OFF.contains(&feature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_off_key_is_a_feature() {
        for key in DEFAULT_OFF {
            assert!(KEYS.contains(key), "{key} is not in KEYS");
            assert!(!default_enabled(key));
        }
        assert!(default_enabled("linkedEditingRange"));
    }
}
