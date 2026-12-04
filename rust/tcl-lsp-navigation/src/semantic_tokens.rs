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

//! LSP responses for captured semantic-token streams.

use ls_types::{
    SemanticToken, SemanticTokens, SemanticTokensDelta, SemanticTokensEdit,
    SemanticTokensFullDeltaResult, SemanticTokensRangeResult, SemanticTokensResult,
};

/// Convert the core's `Vec<u32>` packed semantic-tokens
/// stream (`[deltaLine, deltaCol, length, type, modifiers]`
/// per token) into a `Vec<SemanticToken>` for the wire layer.
#[must_use]
pub fn lift_semantic_token_data(data: &[u32]) -> Vec<SemanticToken> {
    let (tokens, remainder) = data.as_chunks::<5>();
    debug_assert!(remainder.is_empty(), "a captured stream has whole tokens");
    let mut wire_tokens: Vec<SemanticToken> = Vec::with_capacity(tokens.len());
    for chunk in tokens {
        wire_tokens.push(SemanticToken {
            delta_line: chunk[0],
            delta_start: chunk[1],
            length: chunk[2],
            token_type: chunk[3],
            token_modifiers_bitset: chunk[4],
        });
    }
    wire_tokens
}

/// Render the replacement data of a token-aligned edit.
#[must_use]
pub fn token_delta_edit(start: u32, delete_count: u32, data: &[u32]) -> SemanticTokensEdit {
    SemanticTokensEdit {
        start,
        delete_count,
        data: Some(lift_semantic_token_data(data)),
    }
}

/// Attach the cached result identifier to a prepared full response.
#[must_use]
pub fn full_response(mut tokens: SemanticTokens, result_id: String) -> SemanticTokensResult {
    tokens.result_id = Some(result_id);
    SemanticTokensResult::Tokens(tokens)
}

/// Render a range response, which carries no result identifier.
#[must_use]
pub fn range_response(data: &[u32]) -> SemanticTokensRangeResult {
    SemanticTokensRangeResult::Tokens(SemanticTokens {
        result_id: None,
        data: lift_semantic_token_data(data),
    })
}

/// Prefer edits from a validated baseline, including an empty edit list.
/// Otherwise, obtain the full stream on demand. Return `None` if that stream
/// is unavailable.
#[must_use]
pub fn full_delta_response(
    result_id: String,
    edits: Option<Vec<SemanticTokensEdit>>,
    full_data: impl FnOnce() -> Option<Vec<SemanticToken>>,
) -> Option<SemanticTokensFullDeltaResult> {
    let result_id = Some(result_id);
    if let Some(edits) = edits {
        Some(SemanticTokensFullDeltaResult::TokensDelta(
            SemanticTokensDelta { result_id, edits },
        ))
    } else {
        Some(SemanticTokensFullDeltaResult::Tokens(SemanticTokens {
            result_id,
            data: full_data()?,
        }))
    }
}
