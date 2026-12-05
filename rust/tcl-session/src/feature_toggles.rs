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

//! Defaults, updates and scoped overrides for editor feature toggles.

use std::collections::HashMap;

use serde_json::{Map, Value};

/// Resolved `tclLsp.features.*` toggle state.
///
/// Stores explicit editor settings. Unset features use their defaults,
/// and a config pull updates only the keys it carries.
#[derive(Debug, Default, Clone)]
pub struct FeatureToggles {
    set: HashMap<String, bool>,
}

impl FeatureToggles {
    /// Feature keys reported by `getEffectiveConfig`.
    const KEYS: &'static [&'static str] = &[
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
        // Inlay hints split into two independently-toggled families:
        // inferred-type hints and parameter-name hints.  Both
        // default **off** (see `DEFAULT_OFF`).  The legacy `inlayHints`
        // key is accepted on input as an alias for `inlayTypeHints`
        // (see `apply`).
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
        "linkedEditingRange",
        // Opt-in XC100-301 translatability diagnostics for
        // `f5-irules` documents (default **off**).
        "xcDiagnostics",
        // Opt-in cross-file resolution: cross-file W120/W123 suppression
        // and cross-file E002/E003 arity, for *every* dialect (default
        // **off**).
        // Deliberately separate from `xcDiagnostics`, which gates only the
        // f5-irules-specific XC100-301 translatability lints, so a plain
        // Tcl project can opt into cross-file analysis without also opting
        // into an unrelated F5 migration feature.
        "crossFileResolution",
    ];

    /// Opt-in feature keys that report as disabled until an editor enables
    /// them. This keeps provider gates, `getEffectiveConfig` and INI export
    /// in agreement.
    const DEFAULT_OFF: &'static [&'static str] = &[
        "inlayTypeHints",
        "inlayParameterHints",
        "xcDiagnostics",
        "crossFileResolution",
    ];

    fn default_enabled(feature: &str) -> bool {
        !Self::DEFAULT_OFF.contains(&feature)
    }

    /// Read the explicit flag if set, falling back to the feature's default.
    #[must_use]
    pub fn is_enabled(&self, feature: &str) -> bool {
        self.set
            .get(feature)
            .copied()
            .unwrap_or_else(|| Self::default_enabled(feature))
    }

    /// Like [`Self::is_enabled`] but with a default-**off** fallback, for
    /// opt-in features (e.g. `willSaveWaitUntil`) that stay disabled
    /// unless an editor turns them on.
    #[must_use]
    pub fn is_enabled_default_off(&self, feature: &str) -> bool {
        self.set.get(feature).copied().unwrap_or(false)
    }

    /// Merge an editor-supplied `features` object, setting only the
    /// keys it carries (absent keys keep their last-applied value).
    ///
    /// The legacy `inlayHints` alias only sets `inlayTypeHints`. If the same
    /// object supplies both keys, the explicit `inlayTypeHints` flag wins.
    pub fn apply(&mut self, features: &Map<String, Value>) {
        if let Some(flag) = features.get("inlayHints").and_then(Value::as_bool) {
            self.set_flag("inlayTypeHints", flag);
        }
        for (key, value) in features {
            if key == "inlayHints" {
                continue;
            }
            if let Some(flag) = value.as_bool() {
                self.set.insert(key.clone(), flag);
            }
        }
    }

    /// Record a flag explicitly, including flags from dedicated settings
    /// sections such as `tclLsp.xcDiagnostics.enabled`.
    pub fn set_flag(&mut self, feature: &str, value: bool) {
        self.set.insert(feature.to_owned(), value);
    }

    /// Apply explicitly set flags from `overlay` on top of these settings.
    /// A folder inherits the global setting for each key it omits.
    #[must_use]
    pub fn overlaid_with(&self, overlay: &Self) -> Self {
        let mut merged = self.clone();
        for (key, &flag) in &overlay.set {
            merged.set.insert(key.clone(), flag);
        }
        merged
    }

    /// The full resolved `{feature: bool}` map for `getEffectiveConfig`.
    #[must_use]
    pub fn resolved_map(&self) -> Map<String, Value> {
        Self::KEYS
            .iter()
            .map(|&k| (k.to_owned(), Value::Bool(self.is_enabled(k))))
            .collect()
    }
}
