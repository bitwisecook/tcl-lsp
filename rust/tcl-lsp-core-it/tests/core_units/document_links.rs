// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published
// by the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU Affero General Public License for more details.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::Path;
use tcl_lexer::LineIndex;
pub use tcl_lsp_core::document_links::DocumentLink;
use tcl_lsp_core::document_links::*;
pub use tcl_lsp_core::file_uri;

fn profile_for_dialect(dialect: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()
}

fn percent_encode_path(path: &str) -> String {
    file_uri::from_path(Path::new(path), file_uri::FileUriEscaping::PathCharacters)
        .unwrap()
        .strip_prefix("file://")
        .unwrap()
        .to_owned()
}

fn file_uri_for_path(path: &str) -> String {
    tcl_platform::file_uri::from_rooted_spelling(
        path,
        true,
        file_uri::FileUriEscaping::PathCharacters,
    )
    .unwrap()
}

fn path_analysis(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    config: tcl_lexer::LexerConfig,
) -> tcl_compiler::analyser::AnalysisResult {
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        config,
    );
    tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

mod original_document_link_tests;
mod original_hosted_document_link_tests;
mod original_link_parse_purpose_tests;
mod original_logical_link_operand_order_tests;
mod original_logical_link_prefix_tests;
mod tests;
