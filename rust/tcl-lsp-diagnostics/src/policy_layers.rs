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

//! The configuration layers that determine diagnostic policy.

use std::collections::HashSet;

use tcl_ide_diagnostics::diagnostic_policy as core_policy;

/// The three configuration layers one scope resolves its diagnostic policy
/// from, lowest first: the user's global `config.ini`, the editor's
/// `workspace/configuration` payload, and the project's `.tcl-lsp.ini`.
///
/// Kept unmerged, because only the unmerged layers can name the layer that
/// decided a code (`docs/design/compiler/diagnostic-policy.md`
/// § Configuration). The host chooses between the session and folder sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PolicyLayers {
    /// User-wide INI settings.
    pub global: serde_json::Value,
    /// Settings supplied by the editor.
    pub editor: serde_json::Value,
    /// Settings in the workspace INI file.
    pub project: serde_json::Value,
}

impl PolicyLayers {
    /// A builder with the three layers applied, lowest first.
    #[must_use]
    pub fn builder(&self) -> core_policy::PolicyBuilder {
        core_policy::PolicyBuilder::new()
            .layer(core_policy::PolicyLayer::Global, &self.global)
            .layer(core_policy::PolicyLayer::Editor, &self.editor)
            .layer(core_policy::PolicyLayer::Project, &self.project)
    }

    /// The analyser's production-time skip under these layers — the codes
    /// the per-code decision turns off, which it need not compute
    /// ([`core_policy::Policy::production_skip`]). The host applies the same
    /// skip to session and folder analyser settings.
    #[must_use]
    pub fn production_skip(&self) -> HashSet<String> {
        self.builder()
            .build()
            .production_skip()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// [`Self::production_skip`] sorted, as the salsa `AnalyserConfig` input
    /// holds it: a stable order, so an unchanged set never reads as an edit.
    #[must_use]
    pub fn sorted_production_skip(&self) -> Vec<String> {
        let mut skip: Vec<String> = self.production_skip().into_iter().collect();
        skip.sort();
        skip
    }

    /// Every code these layers turn off, sorted — what the configuration
    /// disables ([`core_policy::Policy::disabled_codes`]), a fact code the
    /// analyser still computes included. What the INI export writes; the
    /// analyser's skip is [`Self::production_skip`].
    #[must_use]
    pub fn disabled_codes(&self) -> Vec<String> {
        let mut codes: Vec<String> = self
            .builder()
            .build()
            .disabled_codes()
            .iter()
            .map(ToString::to_string)
            .collect();
        codes.sort();
        codes
    }

    /// The disabled set `getEffectiveConfig` reports, sorted: `skip`, the
    /// analyser's skip in force, plus the fact codes these layers turn off,
    /// which no skip carries ([`core_policy::FACT_CODES`]). Once a
    /// configuration re-pull has settled it is [`Self::disabled_codes`].
    ///
    /// The skip is read rather than re-derived because a re-pull writes it
    /// after the layers, inside the analyser-inputs gate: a client that waits
    /// for a code to leave the list knows the analyser computes it again. A
    /// fact code needs no such wait — the analyser computes it whatever the
    /// layers say, and only the policy, which reads the layers, decides it.
    #[must_use]
    pub fn reported_disabled<'a>(&self, skip: impl IntoIterator<Item = &'a String>) -> Vec<String> {
        let mut codes: std::collections::BTreeSet<String> = skip.into_iter().cloned().collect();
        codes.extend(
            self.builder()
                .build()
                .disabled_codes()
                .into_iter()
                .filter(|code| core_policy::FACT_CODES.contains(code))
                .map(|code| code.to_string()),
        );
        codes.into_iter().collect()
    }
}
