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

use std::path::Path;
pub use tcl_ide_nav::document_links::DocumentLink;
use tcl_ide_nav::document_links::{LinkContext, document_links_from_analysis};
use tcl_lexer::LineIndex;
pub use tcl_source_store::file_uri;

#[path = "fixtures/document_links.rs"]
mod document_links_fixture;
use document_links_fixture::{document_links, document_links_in_context, document_links_with_home};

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

mod original_document_link_tests;
mod original_hosted_document_link_tests;
mod original_link_parse_purpose_tests;
mod original_logical_link_operand_order_tests;
mod original_logical_link_prefix_tests;
mod tests;
