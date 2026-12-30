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
//! What the walk over computed names knows of the commands it meets.

use super::call_start;
use crate::command_binding::cfg::Function as CfgFunction;
use crate::command_binding::ir::DeclaredFrameEffects;
use tcl_lexer::LexerConfig;
use tcl_registry::facts::FactView;
use tcl_registry::frame_effect::FrameEffectSpec;

#[derive(Clone, Copy)]
pub(super) struct Commands<'a> {
    never_run: Option<&'a std::collections::HashSet<u32>>,
    pub(super) registry: FactView<'a>,
    pub(super) declared: &'a DeclaredFrameEffects,
    // None is terminal supplied refusal; Standalone explicitly selects the
    // profile-less standalone mode.
    pub(super) metadata: Option<crate::registry_invocation::InvocationMetadataSelection<'a>>,
    pub(super) standalone: bool,
    /// Nested commands are read from the words' text, for a source whose
    /// walk lost them.
    pub(super) spelled: bool,
}

impl<'a> Commands<'a> {
    pub(super) fn spelled(registry: FactView<'a>, declared: &'a DeclaredFrameEffects) -> Self {
        Self {
            spelled: true,
            ..Self::standalone(registry, declared)
        }
    }

    pub(super) fn standalone(registry: FactView<'a>, declared: &'a DeclaredFrameEffects) -> Self {
        Self {
            registry,
            declared,
            metadata: Some(crate::registry_invocation::InvocationMetadataSelection::Standalone),
            standalone: true,
            spelled: false,
            never_run: None,
        }
    }

    pub(super) fn for_cfg(
        cfg: &'a CfgFunction,
        registry: FactView<'a>,
        config: LexerConfig,
    ) -> Self {
        let owner = &cfg.facts.metadata_context;
        let metadata = if owner
            .source_analysis_input()
            .is_some_and(|input| input.lexer_config().normalized() != config.normalized())
        {
            None
        } else {
            owner.metadata_context(registry)
        };
        Self {
            registry,
            declared: &cfg.declared_frame_effects,
            metadata,
            standalone: owner.is_standalone(),
            spelled: false,
            never_run: Some(&cfg.facts.calls_that_never_run),
        }
    }

    pub(super) fn never_runs(self, tokens: &crate::command_binding::ir::CommandTokens) -> bool {
        self.never_run
            .zip(call_start(tokens))
            .is_some_and(|(calls, start)| calls.contains(&start))
    }

    pub(super) fn declared_frame_effect(self, command: &str) -> Option<FrameEffectSpec> {
        crate::declared_frame_effects::declared_frame_effect_for_metadata(self.declared, command)
    }

    /// Whether a document declaration states that `command` runs in its own
    /// frame or none, so it reaches no name of the caller's.
    pub(super) fn declares_no_caller_frame(self, command: &str) -> bool {
        matches!(
            self.declared
                .get(&tcl_registry::rooted_command_descriptor_label(command)),
            Some(None)
        )
    }
}
