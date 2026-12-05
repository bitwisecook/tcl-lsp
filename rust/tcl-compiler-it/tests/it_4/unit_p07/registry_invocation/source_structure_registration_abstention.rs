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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/registration_abstention.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::registry_invocation::source_structure::OriginalSourceRegistryContext; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::OriginalRegistrySource;
use tcl_binding::registry_invocation::source_structure::*;
use tcl_diagnostics::analyser::state::Analyser;
use tcl_model::input::ResolvedAnalysisInput;

const TWO_ROWS: &str = "set auto_index(a) [list source [file join $dir a.tcl]]\nset auto_index(b) [list source [file join $dir b.tcl]]\n";

fn context(source: &str, version: tcl_dialect::TclVersion) -> OriginalSourceRegistryContext {
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let generation = tcl_registry::model::ingress::static_context_for_profile(profile);
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(
            generation.with_command_store(generation.commands().snapshot().shared_registry()),
        ),
        config,
    );
    tcl_diagnostics::analyser::registry_context::capture_standalone_structure(source, input)
}

#[test]
fn conditional_list_projection_matches_full_written_elements() {
    crate::install_surfaces();
    let source = TWO_ROWS.replace("list source [", "list source -encoding utf-8 [");
    for version in tcl_dialect::TclVersion::ALL {
        let owner = context(&source, version);
        let survey = owner.standalone_schema_abstentions().unwrap();
        let first = u32::try_from(source.find("[list").unwrap() + 1).unwrap();
        let second = u32::try_from(source.rfind("[list").unwrap() + 1).unwrap();
        let projection = survey.list_projection_at(first).unwrap();
        assert!(projection.matches_source_context(&source, &owner));
        assert!(!projection.matches_source_context(&format!("{source}# changed"), &owner));
        assert!(!projection.matches_source_context(&source, &context(&source, version)));
        assert!(survey.list_projection_at(first + 1).is_none());
        assert!(survey.list_projection_at(second).is_none());
        let input = owner.editing_input().clone();
        let full = Analyser::new()
            .with_resolved_input(input.clone())
            .structure_only()
            .analyse(&source, input.unit_profile().name);
        let schema = source_registry_words_at(&source, &full, first).unwrap();
        let elements = schema
            .with_source_schema(input.borrowed_context_registry(), |selected| {
                selected.authored_source_list_arguments()
            })
            .flatten()
            .unwrap()
            .map(|ordinal| {
                assert_eq!(
                    schema.origins()[ordinal + 1],
                    tcl_binding::registry_invocation::InvocationWordOrigin::Written(ordinal + 1)
                );
                schema.original_argument_word(ordinal).unwrap().clone()
            })
            .collect::<Vec<_>>();
        assert_eq!(projection.elements_if_projected(), elements, "{version:?}");
    }
}

#[test]
fn conditional_list_projection_refuses_inert_and_nonlist_commands() {
    crate::install_surfaces();
    let version = tcl_dialect::TclVersion::V8_4;
    let source = format!("set body {{{TWO_ROWS}}}");
    let owner = context(&source, version);
    let survey = owner.standalone_schema_abstentions().unwrap();
    let offset = u32::try_from(source.find("[list").unwrap() + 1).unwrap();
    assert!(survey.list_projection_at(offset).is_none());
    let owner = context(TWO_ROWS, version);
    assert!(
        owner
            .standalone_schema_abstentions()
            .unwrap()
            .list_projection_at(0)
            .is_none()
    );
    for prefix in [
        "rename list saved; ",
        "unavailable; ",
        "interp alias {} make {} list; ",
        "trace add variable dir read callback; ",
    ] {
        let source = format!("{prefix}{TWO_ROWS}");
        assert!(
            context(&source, version)
                .standalone_schema_abstentions()
                .is_none()
        );
    }
}

#[test]
fn standalone_abstention_matches_full_structure_after_original_variable_read() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let owner = context(TWO_ROWS, version);
        let survey = owner
            .standalone_schema_abstentions()
            .expect("complete standalone source prerequisite");
        let first = u32::try_from(TWO_ROWS.find("[list").unwrap() + 1).unwrap();
        let second = u32::try_from(TWO_ROWS.rfind("[list").unwrap() + 1).unwrap();
        assert!(
            survey.at(first).is_none(),
            "existing source schema is not an abstention: {version:?}"
        );
        let certificate = survey
            .at(second)
            .expect("genuine original catalogue absence prerequisite");
        assert!(certificate.matches_source_context(TWO_ROWS, &owner));
        assert!(survey.at(second + 1).is_none(), "interior head offset");
        assert!(
            survey.at(u32::try_from(TWO_ROWS.len()).unwrap()).is_none(),
            "source end is not a command"
        );
        assert!(!certificate.matches_source_context(&format!("{TWO_ROWS}# changed"), &owner));
        let other = context(TWO_ROWS, version);
        assert!(!certificate.matches_source_context(TWO_ROWS, &other));
        let input = owner.editing_input().clone();
        let full = Analyser::new()
            .with_resolved_input(input.clone())
            .structure_only()
            .analyse(TWO_ROWS, input.unit_profile().name);
        assert_eq!(full.resolved_input.as_ref(), Some(owner.editing_input()));
        assert!(
            source_registry_words_at(TWO_ROWS, &full, second).is_none(),
            "{version:?}"
        );
        let before = owner.registration_words_at(first).unwrap();
        let old = source_registry_words_at(TWO_ROWS, &full, first).unwrap();
        assert!(!before.operands_preserve_source_lookup());
        assert_eq!(
            before.operands_preserve_source_lookup(),
            old.operands_preserve_source_lookup()
        );
        assert_eq!(before.origins(), old.origins());
        let (OriginalRegistrySource::Conditional(before), OriginalRegistrySource::Conditional(old)) =
            (before.source(), old.source())
        else {
            panic!("conditional source prerequisite: {version:?}")
        };
        assert_eq!(before.obligations(), old.obligations(), "{version:?}");
    }
}

#[test]
fn standalone_abstention_rejects_body_directive_shadow_and_malformed_inputs() {
    crate::install_surfaces();
    let version = tcl_dialect::TclVersion::V8_6;
    let prepared = context(TWO_ROWS, version);
    let general = tcl_diagnostics::analyser::registry_context::capture(
        TWO_ROWS,
        prepared.editing_input().clone(),
    );
    assert!(
        general.standalone_schema_abstentions().is_none(),
        "general settings cannot claim structural settings"
    );
    for prefix in [
        "# tcl-lsp: supports tcl 8.6-9.0\n",
        "# tcl-lsp: stubs-begin\n# tcl-lsp: stub list {args}\n# tcl-lsp: stubs-end\n",
        "# tcl-lsp: package custom provides Tk\n",
        "proc list args {return ignored}; ",
        "rename list saved; ",
        "unavailable; ",
        "trace add variable dir read callback; ",
    ] {
        let source = format!("{prefix}{TWO_ROWS}");
        assert!(
            context(&source, version)
                .standalone_schema_abstentions()
                .is_none(),
            "{prefix}"
        );
    }
    let malformed = format!("{TWO_ROWS}set broken [");
    assert!(
        context(&malformed, version)
            .standalone_schema_abstentions()
            .is_none()
    );
    let expanded = format!("{{*}}$unknown\n{TWO_ROWS}");
    assert!(
        context(&expanded, version)
            .standalone_schema_abstentions()
            .is_none()
    );
    let source = format!("set body {{{TWO_ROWS}}}");
    let owner = context(&source, version);
    let survey = owner.standalone_schema_abstentions().unwrap();
    let offset = u32::try_from(source.rfind("[list").unwrap() + 1).unwrap();
    assert!(
        survey.at(offset).is_none(),
        "inert body text is not command-substitution ancestry"
    );
}
