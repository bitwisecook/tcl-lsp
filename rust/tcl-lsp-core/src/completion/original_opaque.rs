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

//! Registry command authoring inside a genuine retained opaque-script operand.

use tcl_compiler::analyser::AnalysisResult;

use super::CompletionItem;

pub(super) fn items(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    offer_registry: bool,
    current: &crate::original_context::CurrentSourceContext<'_>,
) -> Option<Vec<CompletionItem>> {
    let position =
        crate::original_context::CurrentSourcePosition::capture(source, analysis, line, character)?;
    let authoring = crate::source_structure::SourceStructure::opaque_script_authoring_at(
        source,
        analysis,
        position.offset(),
    )?;
    // This route has only a command-authoring purpose. It cannot fall through
    // into variable, argument, Scoped, workspace or enclosing-frame advice.
    let Some(prefix) = authoring.command_prefix(source, analysis, position.offset()) else {
        return Some(Vec::new());
    };
    let Some(partial) = tcl_syntax::word_rules::original_word_cursor_literal_prefix(&prefix) else {
        return Some(Vec::new());
    };
    if !offer_registry {
        return Some(Vec::new());
    }
    let items = super::builtin_completions(
        current.registry(),
        current.profile(),
        &partial,
        &rustc_hash::FxHashMap::default(),
        false,
        analysis,
        crate::oo_dispatch::OoFrame {
            resolves: false,
            method: false,
        },
    );
    Some(super::original_word_completion_edits(
        source, line, &prefix, items,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    fn complete(marked: &str) -> Vec<CompletionItem> {
        let cursor = u32::try_from(marked.find("<|>").unwrap()).unwrap();
        let source = marked.replacen("<|>", "", 1);
        let analysis = Analyser::new().analyse(&source, "sslictcl");
        let position = tcl_lexer::LineIndex::new(&source).position_at_utf16(cursor, &source);
        super::super::completions(
            &source,
            position.line,
            position.character.get(),
            &analysis,
            analysis.resolved_registry(),
            None,
            analysis.resolved_profile().unwrap(),
        )
    }
}
