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

//! The pack store against the live registry: a document and its patch layer over
//! the shipped commands under the collision policy, and the views a sidebar
//! reads from the result.

use serde_json::{Value, json};
use tcl_spec_studio::draft;
use tcl_spec_studio::store::{
    Builtins, Origin, PackStore, Programmed, Resolution, StandingOverride, WriteBack, command_span,
};
use tcl_spectcl::Tier;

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

/// The programmed document every patch test edits: one data table, one
/// helper `proc`, one `foreach`, and nothing a splice could reach.
const PROGRAMMED: &str = "speclib fleet 2.0 {\n    \
         proc fleet-command {name arity} {\n        \
         command fleet::$name {\n            arity $arity\n        }\n    }\n    \
         foreach {name arity} {alpha 1 beta 2} { fleet-command $name $arity }\n}\n";

/// A pack whose declarations are all literal but which wraps them in a
/// program is still a program: no declaration is an expansion, so only
/// the straight-line check catches it — and it must, because the
/// re-render floor would delete the `proc`.
#[test]
fn a_literal_pack_around_a_program_is_still_programmed() {
    crate::install_surfaces();
    let store = PackStore::from_source(
        "speclib demo 2.0 {\n    set width 3\n    \
             command greet {\n        arity $width\n    }\n}\n",
    );
    assert_eq!(
        store.programmed(),
        Some(Programmed::NonCanonicalStatement),
        "{:#?}",
        store.notices()
    );
}

#[test]
fn a_pack_that_names_neither_reports_neither() {
    crate::install_surfaces();
    let store = PackStore::from_source(PACK);
    let view = Resolution::new(Builtins::for_dialect("tcl9.0"), &store).store_view();
    assert_eq!(view["display_name"], Value::Null);
    assert_eq!(view["file_extensions"], json!([]));
}

/// Two edits share one patch pack, and a patch survives a round trip
/// through its own text — which is how a browser reload restores it.
#[test]
fn a_patch_accumulates_and_round_trips_through_its_own_text() {
    crate::install_surfaces();
    let mut store = PackStore::from_source(PROGRAMMED);
    for name in ["fleet::alpha", "fleet::beta"] {
        let draft = store.draft(name).expect("a draft").clone();
        store.set_command(name, &draft, true);
    }
    assert_eq!(store.standing_overrides().len(), 2);
    let patch = store.patch_source().expect("a patch").to_owned();

    let restored = PackStore::from_source_with_patch(PROGRAMMED, &patch);
    assert_eq!(restored.patch_source(), Some(patch.as_str()));
    assert_eq!(restored.standing_overrides().len(), 2);
    assert_eq!(restored.overlay_key(), store.overlay_key());
}

/// A patch that claims a compiled name loads for its author and would be
/// refused by a real `StudioOverride` load — reported, not applied, the
/// same posture the document itself gets.
#[test]
fn a_patch_over_a_compiled_name_reports_its_override_tier_refusal() {
    crate::install_surfaces();
    let mut store = PackStore::from_source(
        "speclib trap 2.0 {\n    set names lsort\n    \
             foreach n $names { command $n -override {\n        arity 1..\n    } }\n}\n",
    );
    assert!(store.programmed().is_some());
    let draft = store.draft("lsort").expect("a draft").clone();
    assert_eq!(
        store.set_command("lsort", &draft, true).how,
        WriteBack::Patched
    );
    let (_, why) = store
        .patch_untrusted_tier_refusal()
        .expect("an override-tier refusal");
    assert!(why.contains("design E-R2"), "{why}");
}

/// A *programmed* document browses its snapshot: the loop's output is
/// browsable, and each derived command is marked as an expansion with
/// the line inside the program that registered it.
#[test]
fn a_programmed_document_browses_its_expansion_with_provenance() {
    crate::install_surfaces();
    let store = PackStore::from_source(
        "speclib fleet 2.0 {\n    \
             proc fleet-command {name} {\n        \
             command fleet::$name {\n            arity 1\n        }\n    }\n    \
             foreach name {alpha beta} { fleet-command $name }\n}\n",
    );
    let names: Vec<&str> = store.commands().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        vec!["fleet::alpha", "fleet::beta"],
        "{:?}",
        store.notices()
    );
    for name in names {
        let site = store.declaration_site(name).expect("a declaration site");
        assert!(site.expanded, "{name}: {site:?}");
        // The line points *into the program* — the registering statement,
        // not a `command` statement in the file, because there is none.
        assert!(site.line > 1, "{name}: {site:?}");
        assert!(
            command_span(store.source(), name).is_none(),
            "{name}: an expanded command has no statement of its own"
        );
    }
}

/// A codegen-axis stamp is authorable — the document and its draft keep
/// the row — but the installed world drops it, as a workspace load does,
/// and the report says so on the command's row. Only the stamp goes.
#[test]
fn a_stamp_is_kept_in_the_document_and_dropped_from_the_installed_world() {
    crate::install_surfaces();
    let store = PackStore::from_source(
        "speclib vendor 2.0 {\n    command vendor::unpack {\n        arity 2..\n        \
             alias_of lassign\n        codegen_hook -native Lassign\n    }\n}\n",
    );
    let draft = store.draft("vendor::unpack").expect("a draft");
    assert!(
        draft
            .get("codegen_hook")
            .is_some_and(|value| !value.is_null()),
        "the draft keeps the row as written: {draft:?}"
    );
    assert_eq!(
        store.stamp_refusals(),
        vec![(
            2,
            "`codegen_hook Lassign` refused for `vendor::unpack`: a trusted workspace pack \
                 may not name a codegen catalogue member; only a bundled pack may carry \
                 `alias_of lassign`'s own stamp"
                .to_owned()
        )]
    );
    assert_eq!(store.patch_stamp_refusals(), [] as [(u32, String); 0]);

    let registry =
        tcl_spectcl::install::registry_for_dialect_with_packs("tcl8.6", &store.pack_set());
    let installed = registry.get("vendor::unpack").expect("installed");
    assert_eq!(installed.codegen_hook, None, "the installed world drops it");
    assert_eq!(installed.arity.min, 2, "and keeps every other fact");
    assert_eq!(installed.alias_of, Some("lassign"));
}

/// A hook hanging off a **subcommand** survives a form edit to the
/// command around it: carry-forward reaches one level down now, so the
/// author's own `const_fold` bytes are spliced back in rather than
/// degrading to a `-native` placeholder and being reported as dropped.
#[test]
fn a_subcommands_hook_body_survives_a_form_edit() {
    crate::install_surfaces();
    let source = "speclib demo 1.0 {\n\
                      command greet {\n\
                      \x20   subcommand hi {\n\
                      \x20       arity 1\n\
                      \x20       const_fold {words ctx} {\n\
                      \x20           result hello\n\
                      \x20       }\n\
                      \x20   }\n\
                      }\n}\n";
    let mut store = PackStore::from_source(source);
    let mut edited = store.draft("greet").expect("greet").clone();
    edited.insert("return_type".to_owned(), json!("String"));

    let write = store.set_command("greet", &edited, false);
    assert_eq!(
        write.dropped,
        Vec::<String>::new(),
        "the subcommand's body is carried forward, not dropped:\n{}",
        store.source()
    );
    assert!(
        store.source().contains("result hello"),
        "the author's own const_fold body survives verbatim:\n{}",
        store.source()
    );
    assert!(
        !store.source().contains("-native"),
        "no placeholder was left behind:\n{}",
        store.source()
    );
    // And it is still a *live* hook after the round trip, not just text.
    let sub_lost = store
        .draft("greet")
        .and_then(|d| d["subcommands"][0].get(draft::UNRENDERABLE_KEY).cloned());
    assert!(
        sub_lost
            .as_ref()
            .and_then(Value::as_array)
            .is_some_and(|lost| lost.iter().any(|k| k == "const_fold")),
        "the reloaded subcommand should carry the folder again: {sub_lost:?}"
    );
}

/// `available?` makes the browsed surface one target's answer, and the
/// store says so.
#[test]
fn a_target_dependent_document_is_flagged() {
    crate::install_surfaces();
    let store = PackStore::from_source(
        "speclib trap 2.0 {\n    default available {tcl 8.6-}\n    \
             command base { arity 1 }\n    if {[available? {tcl 8.6-}]} {\n        \
             command extra { arity 1 }\n    }\n}\n",
    );
    assert!(store.target_dependent());
    assert_eq!(store.commands().len(), 2);
}

/// A stamp in a window is a stamp: the draft keeps the row, the report
/// names it, and the installed world drops it from the windows.
#[test]
fn a_windowed_stamp_is_kept_in_the_document_and_dropped_from_the_installed_world() {
    crate::install_surfaces();
    let store = PackStore::from_source(
        "speclib vendor 2.2 {\n    command vendor::unpack {\n        arity 2..\n        \
             alias_of lassign\n        codegen_hook -native Lassign -introduced 9.0\n    }\n}\n",
    );
    let draft = store.draft("vendor::unpack").expect("a draft");
    assert_eq!(
        draft["codegen_hook_windows"][0]["value"],
        serde_json::json!("Lassign"),
        "the draft keeps the window as written: {draft:?}"
    );
    assert_eq!(
        store.stamp_refusals(),
        vec![(
            2,
            "`codegen_hook Lassign` refused for `vendor::unpack`: a trusted workspace pack \
                 may not name a codegen catalogue member; only a bundled pack may carry \
                 `alias_of lassign`'s own stamp"
                .to_owned()
        )]
    );

    let registry =
        tcl_spectcl::install::registry_for_dialect_with_packs("tcl8.6", &store.pack_set());
    let installed = registry.get("vendor::unpack").expect("installed");
    assert!(
        installed.codegen_hook_windows.is_empty(),
        "no window survives"
    );
    assert_eq!(installed.arity.min, 2, "and every other fact does");
    assert_eq!(installed.alias_of, Some("lassign"));
}

#[test]
fn adding_newer_registry_data_upgrades_the_header_before_the_first_render() {
    crate::install_surfaces();
    let mut store = PackStore::from_source("speclib mylib 1.1 {\n}\n");
    let selected = Builtins::for_dialect("tcl9.0")
        .draft("ttk::treeview")
        .expect("ttk::treeview is a browsable shipped command");
    let write = store.set_command("ttk::treeview", &selected, true);

    assert_eq!(write.how, WriteBack::VocabularyUpgraded);
    assert_eq!(write.upgraded_from.as_deref(), Some("1.1"));
    assert_eq!(
        store.dsl_version(),
        tcl_spec_studio::render_spectcl::DSL_VERSION
    );
    assert!(store.source().contains("command ttk::treeview -override"));
    assert!(
        store.notices().iter().all(|notice| !notice
            .message
            .contains("vocabulary, but this pack declares vocabulary")),
        "an upgraded document must not contain newer words under an older header: {:?}",
        store.notices()
    );
    assert_eq!(
        PackStore::from_source(store.canonical()).dsl_version(),
        tcl_spec_studio::render_spectcl::DSL_VERSION,
        "canonical re-render is stable after the edit-time upgrade"
    );
}

/// A form edit against a programmed pack leaves the source alone and
/// lands as a canonical patch pack in the `StudioOverride` tier.
#[test]
fn an_edit_to_a_programmed_pack_becomes_a_studio_override_patch() {
    crate::install_surfaces();
    let mut store = PackStore::from_source(PROGRAMMED);
    assert_eq!(store.programmed(), Some(Programmed::Expanded));
    let before = store.source().to_owned();

    let mut edited = store.draft("fleet::alpha").expect("a draft").clone();
    edited["arity"] = json!({ "min": 2, "max": 4 });
    let write = store.set_command("fleet::alpha", &edited, true);

    assert_eq!(write.how, WriteBack::Patched);
    assert!(write.dropped.is_empty(), "{:?}", write.dropped);
    assert_eq!(store.source(), before, "the program was rewritten");

    let patch = store.patch_source().expect("a patch pack");
    assert!(
        patch.starts_with("speclib fleet-studio-overrides 2.0 {"),
        "{patch}"
    );
    assert!(
        patch.contains("command fleet::alpha -override {"),
        "{patch}"
    );
    // Canonical by construction: it reloads as itself.
    assert_eq!(
        PackStore::from_source(patch).source(),
        patch,
        "the patch is not canonical"
    );
    // The base declaration is untouched, and the patch is what is live.
    assert_eq!(
        store
            .draft("fleet::alpha")
            .and_then(|d| d["arity"].get("min")),
        Some(&json!(1))
    );
    assert_eq!(
        store
            .effective_draft("fleet::alpha")
            .and_then(|d| d["arity"].get("min")),
        Some(&json!(2))
    );
}

/// The authoring buffer is trusted — a studio author may write an
/// `-override` on a compiled name — and the refusal a workspace load
/// would raise is reported instead of applied.
#[test]
fn an_override_is_authorable_and_its_workspace_refusal_is_reported() {
    crate::install_surfaces();
    let store = PackStore::from_source(
        "speclib demo 2.0 {\n    command lsort -override {\n        arity 1..\n    }\n}\n",
    );
    assert_eq!(store.tier(), Tier::Bundled);
    assert_eq!(store.commands().len(), 1, "{:#?}", store.notices());
    assert!(store.overrides_shipped("lsort"));
    let (line, why) = store
        .untrusted_tier_refusal()
        .expect("a workspace tier would refuse this");
    assert_eq!(line, 2);
    assert!(why.contains("design E-R2"), "{why}");

    // A *workspace* pack is `Provenance::WorkspaceTrusted` (redesign
    // §6.4 keys the untrusted class on the editor's Workspace Trust
    // state, not on where the file was found), so it still loads and
    // still overrides — the report above is the warning about the day
    // it does not.
    let workspace = PackStore::from_source_at_tier(store.source(), Tier::Workspace);
    assert_eq!(workspace.commands().len(), 1);

    // The live Spec Studio override tier *is* untrusted, and refuses it,
    // which is what makes the report meaningful rather than theoretical.
    let override_tier = PackStore::from_source_at_tier(store.source(), Tier::StudioOverride);
    assert_eq!(override_tier.commands(), []);
}

/// Removing the patch restores the base declaration — the promise that
/// makes layering safe to try.
#[test]
fn removing_the_patch_restores_the_base() {
    crate::install_surfaces();
    let mut store = PackStore::from_source(PROGRAMMED);
    let mut edited = store.draft("fleet::alpha").expect("a draft").clone();
    edited["arity"] = json!({ "min": 2, "max": 4 });
    store.set_command("fleet::alpha", &edited, true);
    let key_with_patch = store.overlay_key();

    assert!(store.remove_override("fleet::alpha"));
    assert_eq!(store.patch_source(), None);
    assert_eq!(store.standing_overrides(), [] as [StandingOverride; 0]);
    assert_eq!(store.pack_set().packs.len(), 1);
    assert_ne!(store.overlay_key(), key_with_patch);
    assert_eq!(
        store
            .effective_draft("fleet::alpha")
            .and_then(|d| d["arity"].get("min")),
        Some(&json!(1))
    );
    assert!(!store.remove_override("fleet::alpha"), "already gone");
}

#[test]
fn selecting_a_shipped_command_and_canonicalising_preserves_the_pack_version() {
    crate::install_surfaces();
    // Selecting `doctools::search` seeds it into a fresh
    // 1.1 pack; a naive Pack DSL → Re-render canonically step would rewrite the
    // header to the renderer's newest (1.2) vocabulary. Selection itself
    // is a normal `set_command` write, so exercise the shared store rather
    // than teaching the browser a version rule of its own.
    let mut store = PackStore::from_source("speclib mylib 1.1 {\n}\n");
    let selected = Builtins::for_dialect("tcl9.0")
        .draft("doctools::search")
        .expect("doctools::search is a browsable shipped command");
    store.set_command("doctools::search", &selected, true);
    assert!(store.source().starts_with("speclib mylib 1.1 {"));

    // The browser hydrates every tab from this one stored draft.  Keep
    // the DSL, generated Rust, and Tcl stub outputs coupled so selecting
    // a registry command cannot leave either generated tab blank.
    let hydrated = store
        .draft("doctools::search")
        .expect("selected command is retained in the pack");
    let rust = tcl_spec_studio::render_rs::render(hydrated);
    let stub = tcl_spec_studio::render_stub::render(
        std::slice::from_ref(hydrated),
        tcl_spec_studio::render_stub::Mode::Inline,
        "tcl9.0",
    );
    assert!(
        store
            .source()
            .contains("command doctools::search -override"),
        "DSL tab must contain the selected command:\n{}",
        store.source()
    );
    assert!(
        !rust.trim().is_empty() && rust.contains("doctools::search"),
        "Rust tab must render the selected command:\n{rust}"
    );
    assert!(
        !stub.trim().is_empty() && stub.contains("doctools::search"),
        "Tcl stub tab must render the selected command:\n{stub}"
    );

    let canonical = store.canonical();
    assert!(
        canonical.contains("\nspeclib mylib 1.1 {\n"),
        "canonical rendering must preserve the loaded header:\n{canonical}"
    );
    let round_tripped = PackStore::from_source(canonical);
    assert_eq!(round_tripped.dsl_version(), "1.1");
    assert!(round_tripped.draft("doctools::search").is_some());
    assert!(round_tripped.overrides_shipped("doctools::search"));
}

/// The patch carries the base pack's `default` rows, so a patched command
/// keeps the availability of the one it replaces rather than silently
/// widening it — the "minimal available context" a patch pack needs.
#[test]
fn the_patch_carries_the_base_packs_available_context() {
    crate::install_surfaces();
    let mut store = PackStore::from_source(
        "speclib fleet 2.0 {\n    default available {tcl 8.6-}\n    \
             proc fleet-command {name} {\n        \
             command fleet::$name {\n            arity 1\n        }\n    }\n    \
             foreach name {alpha beta} { fleet-command $name }\n}\n",
    );
    let base = store
        .draft("fleet::alpha")
        .expect("a draft")
        .get("available")
        .cloned();
    store.set_command(
        "fleet::alpha",
        &store.draft("fleet::alpha").expect("a draft").clone(),
        true,
    );
    let patch = store.patch_source().expect("a patch pack");
    assert!(patch.contains("default available"), "{patch}");
    assert_eq!(
        store
            .patch_draft("fleet::alpha")
            .expect("the patched draft")
            .get("available")
            .cloned(),
        base,
        "the patch changed more than the author edited"
    );
}

/// The patch layers over the base by the **shipped** collision policy:
/// second pack in the set, `-override` on every declaration, so the
/// registry the Test tab queries answers with the patched spec.
#[test]
fn the_patch_layers_over_the_base_under_the_collision_policy() {
    crate::install_surfaces();
    let mut store = PackStore::from_source(PROGRAMMED);
    let mut edited = store.draft("fleet::alpha").expect("a draft").clone();
    edited["arity"] = json!({ "min": 2, "max": 4 });
    store.set_command("fleet::alpha", &edited, true);

    let set = store.pack_set();
    assert_eq!(set.packs.len(), 2);
    assert_eq!(set.packs[0].tier, Tier::Workspace);
    assert_eq!(set.packs[1].tier, Tier::StudioOverride);
    assert_eq!(set.packs[1].name, "fleet-studio-overrides");
    assert!(
        set.packs[1].commands.iter().all(|c| c.overrides_shipped),
        "a patch declaration that does not say -override cannot win"
    );

    let registry = Resolution::new(Builtins::for_dialect("tcl"), &store).registry();
    let spec = registry.get("fleet::alpha").expect("the patched command");
    assert_eq!(spec.arity.min, 2);
    // And the command the patch does not mention still comes from the base.
    assert_eq!(
        registry
            .get("fleet::beta")
            .expect("the base command")
            .arity
            .min,
        2
    );
}

#[test]
fn the_resolution_facade_applies_the_shipped_collision_policy() {
    crate::install_surfaces();
    let source = "speclib demo 1.0 {\n\
                      command lsort {\n    arity 1\n}\n\
                      command uplift -override {\n    arity 1\n}\n\
                      command mything {\n    arity 1\n}\n}\n";
    let store = PackStore::from_source(source);
    let builtins = Builtins::for_dialect("tcl9.0");
    let merged = Resolution::new(builtins, &store);

    assert_eq!(merged.origin("lsort"), Some(Origin::Shadowed));
    assert_eq!(merged.origin("mything"), Some(Origin::Pack));
    assert_eq!(merged.origin("lappend"), Some(Origin::Builtin));
    assert_eq!(merged.origin("not::a::command"), None);
    // `uplift` is not a shipped Tcl command, so `-override` is harmless.
    assert_eq!(merged.origin("uplift"), Some(Origin::Pack));

    // Shadowed means the shipped spec is what the editor would use.
    let view = merged.view("lsort").expect("a view for lsort");
    assert_eq!(view["origin"], json!("shadowed"));
    assert_eq!(view["effective"], view["builtin"]);
    assert_ne!(view["pack"], Value::Null);

    let view = merged.view("mything").expect("a view for mything");
    assert_eq!(view["effective"], view["pack"]);
    assert_eq!(view["builtin"], Value::Null);
}

/// The standing-overrides report names the patch, the base, and where the
/// base declaration came from — the data a UI labels a patched row with.
#[test]
fn the_standing_overrides_report_lists_the_patch() {
    crate::install_surfaces();
    let mut store = PackStore::from_source(PROGRAMMED);
    let edited = store.draft("fleet::beta").expect("a draft").clone();
    store.set_command("fleet::beta", &edited, true);

    let standing = store.standing_overrides();
    assert_eq!(standing.len(), 1);
    assert_eq!(standing[0].command, "fleet::beta");
    assert_eq!(standing[0].patch_pack, "fleet-studio-overrides");
    assert_eq!(standing[0].base_pack, "fleet");
    assert!(standing[0].base_expanded);
    assert!(standing[0].base_line.is_some_and(|line| line > 1));

    let view = Resolution::new(Builtins::for_dialect("tcl"), &store).store_view();
    assert_eq!(view["standing_overrides"][0]["command"], "fleet::beta");
    assert_eq!(view["programmed"]["why"], "expanded");
    assert_eq!(view["patch"]["pack"], "fleet-studio-overrides");
    assert_eq!(view["summary"]["standing_overrides"], 1);
}

#[test]
fn the_store_view_counts_what_a_sidebar_shows() {
    crate::install_surfaces();
    let store = PackStore::from_source(PACK);
    let merged = Resolution::new(Builtins::for_dialect("tcl9.0"), &store);
    let view = merged.store_view();
    assert_eq!(view["pack"], json!("demo"));
    assert_eq!(view["summary"]["commands"], json!(2));
    let rows = view["commands"].as_array().expect("rows");
    assert_eq!(rows[0]["name"], json!("greet"));
    assert_eq!(rows[0]["summary"], json!("Say hello."));
    assert!(
        rows[0]["fields_set"].as_u64().is_some_and(|n| n >= 2),
        "{:?}",
        rows[0]
    );
}

#[test]
fn the_views_carry_what_the_pack_calls_itself_and_its_files() {
    crate::install_surfaces();
    let source = "speclib upf 1.1 {\ndisplay_name {IEEE 1801 UPF}\n\
file_extension upf -name {Unified Power Format} -dialect synopsys-eda-tcl\n\
command add_parameter {\narity 1..\n}\n}\n";
    let store = PackStore::from_source(source);
    let resolution = Resolution::new(Builtins::for_dialect("synopsys-eda-tcl"), &store);

    let view = resolution.store_view();
    assert_eq!(view["display_name"], json!("IEEE 1801 UPF"));
    assert_eq!(
        view["file_extensions"],
        json!([{
            "extension": "upf",
            "display_name": "Unified Power Format",
            "dialect": "synopsys-eda-tcl",
        }])
    );

    let command = resolution
        .view("add_parameter")
        .expect("the pack's command");
    assert_eq!(command["pack_display_name"], json!("IEEE 1801 UPF"));
    assert_eq!(command["pack_file_extensions"], view["file_extensions"]);
}

#[test]
fn validation_reports_what_the_loader_dropped() {
    crate::install_surfaces();
    let source = "speclib demo 1.0 {\ncommand greet {\n    arity 1\n    nonsense yes\n}\n}\n";
    let store = PackStore::from_source(source);
    let merged = Resolution::new(Builtins::for_dialect("tcl9.0"), &store);
    let report = merged.validate();
    let notices = report["notices"].as_array().expect("notices");
    assert_eq!(notices.len(), 1, "{report}");
    assert_eq!(notices[0]["context"], json!("command greet"));
    assert!(
        notices[0]["reason"]
            .as_str()
            .is_some_and(|r| r.contains("nonsense")),
        "{report}"
    );
    assert_eq!(report["summary"]["notices"], json!(1));
    assert_eq!(report["commands"][0]["name"], json!("greet"));
}
