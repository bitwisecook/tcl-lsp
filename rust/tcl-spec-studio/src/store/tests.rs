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

const PACK: &str = r"# A hand-written banner the studio must never eat.

speclib demo 1.0 {

# Why greet exists, in the author's own words.
command greet {
    arity 1..2
    hover {
        summary {Say hello.}
    }
}

# And a second one, with its own comment.
command farewell {
    arity 1
}

}
";

#[test]
fn the_document_is_the_store_and_drafts_are_derived_from_it() {
    let store = PackStore::from_source(PACK);
    assert_eq!(store.name(), "demo");
    assert_eq!(store.dsl_version(), "1.0");
    let names: Vec<&str> = store.commands().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["greet", "farewell"]);
    assert_eq!(store.source(), PACK, "the source is kept verbatim");
    assert_eq!(
        store.draft("greet").and_then(|d| d.get("name")),
        Some(&json!("greet"))
    );
}

#[test]
fn a_command_span_covers_exactly_its_statement() {
    let span = command_span(PACK, "farewell").expect("farewell is declared");
    assert_eq!(&PACK[span], "command farewell {\n    arity 1\n}");
}

#[test]
fn the_store_index_matches_the_public_source_queries() {
    let store = PackStore::from_source(PACK);
    assert_eq!(store.source_index().pack_body, pack_body(PACK));
    for (name, _) in store.commands() {
        let indexed = store
            .source_index()
            .command(name)
            .map(|command| command.statement.clone());
        assert_eq!(indexed, command_span(PACK, name), "{name}");
    }
    assert!(store.source_index().command("not-declared").is_none());
}

#[test]
fn the_pack_body_span_is_the_contents_of_the_speclib_braces() {
    let body = pack_body(PACK).expect("a speclib body");
    let text = &PACK[body];
    assert!(
        text.trim_start().starts_with("# Why greet exists"),
        "{text}"
    );
    assert!(text.trim_end().ends_with('}'), "{text}");
    assert!(!text.contains("speclib demo"));
}

#[test]
fn a_form_edit_splices_and_leaves_every_other_byte_alone() {
    let mut store = PackStore::from_source(PACK);
    let mut edited = store.draft("greet").expect("greet").clone();
    edited.insert("return_type".to_owned(), json!("String"));

    assert_eq!(
        store.set_command("greet", &edited, false).how,
        WriteBack::Spliced
    );

    let text = store.source();
    assert!(
        text.contains("# A hand-written banner the studio must never eat."),
        "{text}"
    );
    assert!(
        text.contains("# And a second one, with its own comment."),
        "{text}"
    );
    assert!(
        text.contains("command farewell {\n    arity 1\n}"),
        "{text}"
    );
    assert!(text.contains("return_type"), "{text}");
    assert_eq!(
        store.draft("greet").and_then(|d| d.get("return_type")),
        Some(&json!("String"))
    );
    // Untouched neighbours keep their drafts byte for byte.
    assert_eq!(
        store.draft("farewell").and_then(|d| d.get("arity")),
        PackStore::from_source(PACK)
            .draft("farewell")
            .and_then(|d| d.get("arity"))
    );
}

#[test]
fn the_comment_inside_the_edited_command_is_the_documented_casualty() {
    // The banner above the command survives (it is not part of the
    // statement); a comment *inside* the braces does not. That is the
    // limitation this module's header states, pinned as a test so it
    // cannot regress into a surprise.
    let source = "speclib demo 1.0 {\ncommand greet {\n    # inside\n    arity 1\n}\n}\n";
    let mut store = PackStore::from_source(source);
    let mut edited = store.draft("greet").expect("greet").clone();
    edited.insert("return_type".to_owned(), json!("String"));
    store.set_command("greet", &edited, false);
    assert!(!store.source().contains("# inside"), "{}", store.source());
}

/// The bug this exists to stop: a form edit deleting the author's Tcl.
///
/// A hook body loads into a function pointer, so the draft the form holds
/// records only "set, expression not recovered" — render that back and the
/// body is gone. The write-back has to carry the original statement across
/// verbatim.
#[test]
fn a_form_edit_does_not_delete_a_hook_body_it_cannot_re_render() {
    let source = "speclib demo 1.0 {\n\
                      command greet {\n\
                      \x20   arity 1..2\n\
                      \x20   arg_role_resolver {words ctx} {\n\
                      \x20       role 1 Body\n\
                      \x20   }\n\
                      }\n}\n";
    let mut store = PackStore::from_source(source);
    let mut edited = store.draft("greet").expect("greet").clone();
    edited.insert("return_type".to_owned(), json!("String"));

    let write = store.set_command("greet", &edited, false);
    assert_eq!(write.how, WriteBack::Spliced);
    assert_eq!(write.dropped, Vec::<String>::new(), "{}", store.source());
    assert!(
        store.source().contains("arg_role_resolver {words ctx} {"),
        "the hook body must survive a form edit:\n{}",
        store.source()
    );
    assert!(
        store.source().contains("role 1 Body"),
        "the hook body's own text, verbatim:\n{}",
        store.source()
    );
    assert!(store.source().contains("return_type"), "{}", store.source());
    // And it is still a *live* hook after the round trip, not just text.
    assert!(
        store
            .draft("greet")
            .and_then(|d| d.get(draft::UNRENDERABLE_KEY))
            .and_then(Value::as_array)
            .is_some_and(|lost| lost.iter().any(|k| k == "arg_role_resolver")),
        "the reloaded command should carry the resolver again"
    );
}

/// A `state_transitions` resolver body is the author's Tcl like any other
/// hook body: a form edit carries the whole block forward verbatim, and
/// the reloaded command carries the descriptor again.
#[test]
fn a_state_transitions_resolver_body_survives_a_form_edit() {
    let source = "speclib demo 2.1 {\n\
                      command link {\n\
                      \x20   arity 2..\n\
                      \x20   state_transitions {\n\
                      \x20       argument_shape Positional\n\
                      \x20       resolver {words ctx} {\n\
                      \x20           alias 1 0\n\
                      \x20       }\n\
                      \x20       commit MayCommitBeforeAbruptCompletion\n\
                      \x20   }\n\
                      }\n}\n";
    let mut store = PackStore::from_source(source);
    let mut edited = store.draft("link").expect("link").clone();
    edited.insert("return_type".to_owned(), json!("String"));

    let write = store.set_command("link", &edited, false);
    assert_eq!(write.dropped, Vec::<String>::new(), "{}", store.source());
    assert!(
        store.source().contains("alias 1 0"),
        "the resolver body survives verbatim:\n{}",
        store.source()
    );
    assert!(
        store
            .source()
            .contains("commit MayCommitBeforeAbruptCompletion"),
        "{}",
        store.source()
    );
    assert!(store.source().contains("return_type"), "{}", store.source());
    assert!(
        store
            .draft("link")
            .and_then(|d| d.get(draft::UNRENDERABLE_KEY))
            .and_then(Value::as_array)
            .is_some_and(|lost| lost.iter().any(|k| k == "state_transitions")),
        "the reloaded command carries the descriptor again"
    );
}

#[test]
fn renaming_a_command_edits_it_where_it_stands() {
    let mut store = PackStore::from_source(PACK);
    let mut edited = store.draft("greet").expect("greet").clone();
    edited.insert("name".to_owned(), json!("salute"));

    assert_eq!(
        store.set_command("greet", &edited, false).how,
        WriteBack::Spliced
    );
    let names: Vec<&str> = store.commands().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        vec!["salute", "farewell"],
        "a rename must not move the command to the end of the file"
    );
    assert!(
        store.source().contains("# Why greet exists"),
        "{}",
        store.source()
    );
}

#[test]
fn a_new_command_is_appended_to_the_pack_body() {
    let mut store = PackStore::from_source(PACK);
    let mut fresh = draft::default_command_draft();
    fresh.insert("name".to_owned(), json!("wave"));
    fresh.insert("arity".to_owned(), json!({ "min": 1, "max": 1 }));

    store.set_command("wave", &fresh, false);
    let names: Vec<&str> = store.commands().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["greet", "farewell", "wave"]);
    assert!(
        store.source().contains("# A hand-written banner"),
        "{}",
        store.source()
    );
}

#[test]
fn removing_a_command_takes_its_statement_and_nothing_else() {
    let mut store = PackStore::from_source(PACK);
    assert!(store.remove_command("greet"));
    let names: Vec<&str> = store.commands().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["farewell"]);
    assert!(store.source().contains("# A hand-written banner"));
    assert!(store.source().contains("# And a second one"));
    assert!(!store.remove_command("greet"), "already gone");
}

#[test]
fn an_empty_store_is_valid_dsl_that_loads_back_as_itself() {
    let store = PackStore::empty("mylib");
    assert_eq!(store.name(), "mylib");
    assert_eq!(store.commands(), []);
    assert!(store.source().contains(&format!(
        "speclib mylib {} {{",
        crate::render_spectcl::DSL_VERSION
    )));
}

#[test]
fn override_survives_a_write_back() {
    let source = "speclib demo 1.0 {\ncommand lsort -override {\n    arity 1\n}\n}\n";
    let mut store = PackStore::from_source(source);
    assert!(store.overrides_shipped("lsort"));
    let mut edited = store.draft("lsort").expect("lsort").clone();
    edited.insert("return_type".to_owned(), json!("List"));
    store.set_command("lsort", &edited, true);
    assert!(
        store.overrides_shipped("lsort"),
        "-override must survive a form edit:\n{}",
        store.source()
    );
}

#[test]
fn a_document_that_is_not_a_pack_loads_as_an_empty_store_with_a_notice() {
    let store = PackStore::from_source("this is not a pack\n");
    assert_eq!(store.commands(), []);
    assert_ne!(store.notices(), []);
    // And it can still be written to — the write-back falls through to the
    // re-render floor, which produces a real pack.
    let mut store = store;
    let mut fresh = draft::default_command_draft();
    fresh.insert("name".to_owned(), json!("wave"));
    assert_eq!(
        store.set_command("wave", &fresh, false).how,
        WriteBack::Rerendered
    );
    assert_eq!(store.commands().len(), 1);
}

#[test]
fn canonical_rendering_round_trips_the_declared_commands() {
    let store = PackStore::from_source(PACK);
    let canonical = PackStore::from_source(store.canonical());
    let before: Vec<&str> = store.commands().iter().map(|(n, _)| n.as_str()).collect();
    let after: Vec<&str> = canonical
        .commands()
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(before, after);
    for (name, d) in store.commands() {
        assert_eq!(canonical.draft(name), Some(d), "{name} changed meaning");
    }
}

// ── The evaluation loader underneath (design E §15.2) ─────────────

/// A canonical document is observably what it always was: the store
/// browses the same commands, in the same order, with the same drafts.
#[test]
fn a_canonical_document_is_unchanged_by_evaluation() {
    let store = PackStore::from_source(PACK);
    assert_eq!(store.name(), "demo");
    let names: Vec<&str> = store.commands().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["greet", "farewell"]);
    assert!(!store.target_dependent());
    assert_eq!(store.untrusted_tier_refusal(), None);
    // Every declaration is a statement in this document, so none is an
    // expansion.
    for (name, _) in store.commands() {
        let site = store.declaration_site(name).expect("a declaration site");
        assert!(!site.expanded, "{name}: {site:?}");
        assert!(site.line > 0, "{name}: {site:?}");
        assert_eq!(site.file, None);
    }
}

// ── E-R12: patch-pack editing ──────────────────────────────────────

/// A canonical pack is canonical, and the studio keeps editing it in
/// place — the property the round-trip suite rests on.
#[test]
fn a_canonical_document_is_not_programmed() {
    let store = PackStore::from_source(PACK);
    assert_eq!(store.programmed(), None);
    assert_eq!(store.patch_source(), None);
    assert_eq!(
        store.standing_overrides(),
        [] as [crate::store::patch_packs::StandingOverride; 0]
    );
}

#[test]
fn original_pack_store_keeps_file_bom_and_nested_splice_geometry() {
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    let source = "\u{feff}speclib demo 1.0 {\ncommand visible {arity 0}\n\u{feff}command hidden {arity 0}\n}\n";
    let store = PackStore::from_source(source);
    assert_eq!(store.source(), source);
    assert_eq!(store.name(), "demo");
    assert_eq!(store.dsl_version(), "1.0");
    assert!(store.draft("visible").is_some());
    assert!(store.draft("hidden").is_none());
    let body = pack_body(source).expect("same genuine file body");
    let visible = command_span(source, "visible").expect("same original command extent");
    assert_eq!(&source[visible.clone()], "command visible {arity 0}");
    assert!(body.start <= visible.start && visible.end <= body.end);
    assert!(command_span(source, "hidden").is_none());
    let root = segments(source, SourceSegmentationPurpose::WholeInput);
    assert_eq!(root[0].words[0], "speclib");
    assert_eq!(root[0].span.start, '\u{feff}'.len_utf8());
    let block = "\u{feff}command generated {arity 0}";
    let nested = segments(block, SourceSegmentationPurpose::NestedScript);
    assert_eq!(nested[0].words[0], "\u{feff}command");
    assert_eq!(nested[0].span.start, 0);
    assert_eq!(
        segments(&source[body], SourceSegmentationPurpose::NestedScript)[1].words[0],
        "\u{feff}command"
    );
}
