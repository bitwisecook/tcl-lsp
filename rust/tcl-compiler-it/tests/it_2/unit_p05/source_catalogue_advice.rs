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

//! Moved from `tcl-compiler/src/command_binding/source_catalogue_advice.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::registry_invocation::source_structure::source_registry_words;

/// The composed-callback-prefix probe with one added statement. The
/// computed `eval` is what withdraws the command world before the
/// callback is registered: its script is not known, so it may rebind
/// anything. `namespace code` runs nothing and cannot supply that.
const SOURCE: &str = concat!(
    "set ::hook {}\n",
    "interp alias {} ::makePrefix {} ::list\n",
    "oo::class create C {\n",
    "    method tick {fixed} {set ::observed [list tick $fixed]}\n",
    "    method setup {} {\n",
    "        eval $::hook\n",
    "        set cb [namespace code [::makePrefix my tick {a b}]]\n",
    "        after idle $cb\n",
    "    }\n",
    "}\n",
    "C create object; object setup; update; set ::observed\n",
);

fn analyse(source: &str, release: &str) -> AnalysisResult {
    let environment = tcl_registry::model::ingress::resolve_environment(release);
    let profile = environment.analyser_profile();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        environment.default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

fn callback(source: &str, analysis: &AnalysisResult) -> tcl_source::segment::SegmentedCommand {
    let offset = source.find("after idle $cb").unwrap();
    tcl_source::segment::segment_commands_with_offset_and_config(
        &source[offset..offset + "after idle $cb".len()],
        u32::try_from(offset).unwrap(),
        analysis.resolved_input.as_ref().unwrap().lexer_config(),
    )
    .remove(0)
}

#[test]
fn called_receiver_catalogue_keeps_source_barriers_and_currency() {
    crate::install_surfaces();
    for release in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for prefix in ["proc after args {}\n", "rename ::after {}\n"] {
            let source = format!("{prefix}{SOURCE}");
            let analysis = analyse(&source, release);
            let command = callback(&source, &analysis);
            assert!(
                source_registry_words(&source, &analysis, &command).is_none(),
                "{release}/{prefix}"
            );
        }
        let analysis = analyse(SOURCE, release);
        let command = callback(SOURCE, &analysis);
        let changed = format!("{SOURCE}# changed whole source\n");
        assert!(source_registry_words(&changed, &analysis, &command).is_none());
        let mut foreign = analysis.clone();
        foreign.body_lexer_config.as_mut().unwrap().expand_syntax ^= true;
        assert!(source_registry_words(SOURCE, &foreign, &command).is_none());
    }
}
