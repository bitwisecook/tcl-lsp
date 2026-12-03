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

use tcl_lexer::LexerConfig;
use tcl_syntax::naming::{AuthoredCompactNameSequence, scalar_source_reference};

#[test]
fn aggressive_alias_candidates_reject_only_observed_spellings_under_whole_config() {
    let observed = ["a", "b", "$c", "c(index)", "::c", "é"];
    let config = LexerConfig {
        strict_quoting: true,
        leading_bom: tcl_lexer::LeadingBom::Skip,
        ..LexerConfig::default()
    };
    let proposal = AuthoredCompactNameSequence::new(config)
        .next_avoiding_observed(|name| observed.contains(&name), Some(3))
        .unwrap();
    assert_eq!(proposal.config(), config);
    let proposed_name = proposal.into_name();
    assert_eq!(proposed_name, "c");
    assert_eq!(
        scalar_source_reference(&proposed_name, config, false).as_deref(),
        Some("$c")
    );
}
