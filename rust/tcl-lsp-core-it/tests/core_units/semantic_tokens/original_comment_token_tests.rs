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

use super::*;
use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::LineIndex;
use tcl_lsp_core::semantic_tokens::full_with_cu_and_analysis;
fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == name)
            .unwrap(),
    )
    .unwrap()
}

fn analysis(source: &str) -> AnalysisResult {
    let mut registry = CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "held-script",
        arity: tcl_registry::Arity::exact(1),
        arg_roles: &[(0, tcl_registry::ArgRole::Body)],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let profile = tcl_lsp_core::profile_for_dialect("tcl8.6");
    let config = tcl_lexer::LexerConfig {
        strict_quoting: true,
        ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
    };
    let context = tcl_registry::model::ingress::context_for_profile(profile)
        .with_command_store(registry.snapshot().shared_registry());
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(context),
        config,
    );
    tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

fn comments(source: &str, analysis: &AnalysisResult) -> Vec<String> {
    let index = LineIndex::new(source);
    let fallback = self::analysis(source);
    let registry = analysis
        .resolved_registry()
        .or_else(|| fallback.resolved_registry())
        .unwrap();
    let profile = analysis
        .resolved_profile()
        .unwrap_or_else(|| tcl_lsp_core::profile_for_dialect("tcl8.6"));
    let tokens = full_with_cu_and_analysis(source, profile, registry, None, Some(analysis));
    let kind = token_kind("comment");
    let (mut line, mut column) = (0, 0);
    let mut comments = Vec::new();
    for token in tokens.data.chunks(5) {
        if token[0] > 0 {
            line += token[0];
            column = token[1];
        } else {
            column += token[1];
        }
        if token[3] == kind {
            let start = index.offset_at_utf16(line, tcl_lexer::Utf16Col::new(column), source);
            let end =
                index.offset_at_utf16(line, tcl_lexer::Utf16Col::new(column + token[2]), source);
            comments.push(source[start as usize..end as usize].to_owned());
        }
    }
    comments
}

#[test]
fn original_comment_tokens_share_real_phase_and_preserve_inline_comments() {
    super::super::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "set data {\n# inert brace\n}\nset data \"quoted\n# inert quote\"\n# physical\nputs ok ;# tail\nheld-script {\n# selected body\nputs é ;# selected tail\n}\nunknown-script {\n# unavailable body\n}\n";
    let analysis = analysis(source);
    assert_eq!(
        comments(source, &analysis),
        vec!["# physical", "# tail", "# selected body", "# selected tail"]
    );
    let physical =
        tcl_compiler::analyser::utils::script_comment_facts_from_analysis(source, &analysis)
            .unwrap();
    assert_eq!(
        physical
            .iter()
            .map(|fact| fact.text.as_str())
            .collect::<Vec<_>>(),
        vec!["# physical", "# selected body"]
    );
    let shadowed =
        "proc held-script args {}\nheld-script {\n# no selected body\n}\nputs ok ;# still a tail\n";
    let shadowed_analysis = self::analysis(shadowed);
    assert_eq!(
        comments(shadowed, &shadowed_analysis),
        vec!["# still a tail"]
    );
}

#[test]
fn original_comment_tokens_refuse_foreign_source_or_missing_full_context() {
    super::super::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "# retained\nheld-script {\n# owned\n}\n";
    let analysis = analysis(source);
    assert_eq!(comments(source, &analysis), vec!["# retained", "# owned"]);
    assert_eq!(
        comments(&format!("{source} "), &analysis),
        [] as [std::string::String; 0]
    );
    let mut changed = analysis.clone();
    changed.resolved_input = None;
    assert_eq!(comments(source, &changed), [] as [std::string::String; 0]);
    let mut changed = analysis.clone();
    changed.body_lexer_config.as_mut().unwrap().strict_quoting = false;
    assert_eq!(comments(source, &changed), [] as [std::string::String; 0]);
    let mut changed = analysis.clone();
    let profile = tcl_lsp_core::profile_for_dialect("tcl8.6");
    changed.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::context_for_profile(profile),
        analysis.body_lexer_config.unwrap(),
    ));
    assert_eq!(comments(source, &changed), [] as [std::string::String; 0]);
}
