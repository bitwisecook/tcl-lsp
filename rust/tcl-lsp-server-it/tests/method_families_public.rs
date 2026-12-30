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

#![recursion_limit = "256"]

use tcl_lsp_server_it::readonly_reports_support as support;

use serde_json::{Value, json};
use support::Session;

const LANG: &str = "tcl9.0";

async fn open(session: &mut Session, documents: &[(&str, &str)]) {
    for (uri, source) in documents {
        session.open(uri, source, LANG).await;
    }
}

async fn lsp(
    session: &mut Session,
    method: &str,
    uri: &str,
    position: (u32, u32),
    extra: Value,
) -> Value {
    let mut params = json!({
        "textDocument": {"uri": uri},
        "position": {"line": position.0, "character": position.1}
    });
    if let (Some(object), Some(extra)) = (params.as_object_mut(), extra.as_object()) {
        object.extend(extra.clone());
    }
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

async fn references(
    session: &mut Session,
    uri: &str,
    position: (u32, u32),
    include_declaration: bool,
) -> Vec<Value> {
    lsp(
        session,
        "textDocument/references",
        uri,
        position,
        json!({"context": {"includeDeclaration": include_declaration}}),
    )
    .await
    .as_array()
    .cloned()
    .unwrap_or_default()
}

async fn rename(session: &mut Session, uri: &str, position: (u32, u32), name: &str) -> Value {
    lsp(
        session,
        "textDocument/rename",
        uri,
        position,
        json!({"newName": name}),
    )
    .await
}

fn has_location(rows: &[Value], uri: &str, line: u64) -> bool {
    rows.iter().any(|row| {
        row["uri"] == uri && row.pointer("/range/start/line").and_then(Value::as_u64) == Some(line)
    })
}

fn edit_lines(edit: &Value, uri: &str) -> Vec<(u64, String)> {
    edit.get("changes")
        .and_then(|changes| changes.get(uri))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|row| {
            (
                row.pointer("/range/start/line")
                    .and_then(Value::as_u64)
                    .unwrap(),
                row["newText"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn rename_spans_override_family_through_lsp() {
    let mut session = Session::start().await;
    let animal = "file:///mf-override/animal.tcl";
    let dog = "file:///mf-override/dog.tcl";
    open(&mut session, &[
        (animal, "oo::class create Animal {\n    method speak {} {}\n}\n"),
        (dog, "source animal.tcl; oo::class create Dog {\n    superclass Animal\n    method speak {} {}\n}\nset d [Dog new]\n$d speak\n"),
    ]).await;
    let result = rename(&mut session, animal, (1, 11), "vocalise").await;
    assert!(!edit_lines(&result, animal).is_empty(), "{result}");
    let dog_edits = edit_lines(&result, dog);
    assert!(dog_edits.contains(&(2, "vocalise".into())));
    assert!(dog_edits.contains(&(5, "vocalise".into())));
    session.stop().await;
}

#[tokio::test]
async fn rename_reaches_subclass_only_document_through_lsp() {
    let mut session = Session::start().await;
    let animal = "file:///mf-inherited-rename/animal.tcl";
    let dog = "file:///mf-inherited-rename/dog.tcl";
    open(&mut session, &[
        (animal, "oo::class create Animal {\n    method speak {} {}\n}\n"),
        (dog, "source animal.tcl; oo::class create Dog {\n    superclass Animal\n    method describe {} { my speak }\n}\nset d [Dog new]\n$d speak\n"),
    ]).await;
    let result = rename(&mut session, animal, (1, 11), "vocalise").await;
    let edits = edit_lines(&result, dog);
    assert!(edits.contains(&(2, "vocalise".into())), "{result}");
    assert!(edits.contains(&(5, "vocalise".into())), "{result}");
    session.stop().await;
}

#[tokio::test]
async fn classmethod_rename_reaches_subclass_only_document_through_lsp() {
    let mut session = Session::start().await;
    let factory = "file:///mf-classmethod-rename/factory.tcl";
    let subfactory = "file:///mf-classmethod-rename/subfactory.tcl";
    open(&mut session, &[
        (factory, "oo::class create Factory {\n    classmethod make {} { return [Factory new] }\n}\n"),
        (subfactory, "source factory.tcl; oo::class create SubFactory {\n    superclass Factory\n}\nSubFactory make\n"),
    ]).await;
    let result = rename(&mut session, factory, (1, 16), "build").await;
    assert!(
        edit_lines(&result, subfactory).contains(&(3, "build".into())),
        "{result}"
    );
    session.stop().await;
}

async fn rename_lines(source: &str, position: (u32, u32)) -> Vec<u64> {
    let mut session = Session::start().await;
    let uri = "file:///mf-disambiguate/dual.tcl";
    open(&mut session, &[(uri, source)]).await;
    let result = rename(&mut session, uri, position, "build").await;
    let mut lines = edit_lines(&result, uri)
        .into_iter()
        .filter_map(|(line, name)| (name == "build").then_some(line))
        .collect::<Vec<_>>();
    lines.sort_unstable();
    session.stop().await;
    lines
}

#[tokio::test]
async fn rename_disambiguates_method_and_classmethod_of_same_name_through_lsp() {
    let method_first = "oo::class create Factory {\n    method make {} { return 1 }\n    classmethod make {} { return obj }\n}\nset f [Factory new]\n$f make\nFactory make\n";
    assert_eq!(rename_lines(method_first, (1, 11)).await, [1]);
    assert_eq!(rename_lines(method_first, (2, 16)).await, [2, 5, 6]);
    let classmethod_first = "oo::class create Factory {\n    classmethod make {} { return obj }\n    method make {} { return 1 }\n}\nset f [Factory new]\n$f make\nFactory make\n";
    assert_eq!(rename_lines(classmethod_first, (1, 16)).await, [1, 6]);
    assert_eq!(rename_lines(classmethod_first, (2, 11)).await, [2, 5]);
}

#[tokio::test]
async fn references_cover_override_family_and_declaration_option_through_lsp() {
    let mut session = Session::start().await;
    let animal = "file:///mf-override-refs/animal.tcl";
    let dog = "file:///mf-override-refs/dog.tcl";
    open(&mut session, &[
        (animal, "oo::class create Animal {\n    method speak {} {}\n}\n"),
        (dog, "source animal.tcl; oo::class create Dog {\n    superclass Animal\n    method speak {} {}\n}\nset d [Dog new]\n$d speak\n"),
    ]).await;
    let included = references(&mut session, animal, (1, 11), true).await;
    // An override is a declaration of its own, not a use of this one (#2596).
    assert!(!has_location(&included, dog, 2), "{included:?}");
    assert!(has_location(&included, dog, 5), "{included:?}");
    let excluded = references(&mut session, animal, (1, 11), false).await;
    assert!(!has_location(&excluded, dog, 2), "{excluded:?}");
    assert!(has_location(&excluded, dog, 5), "{excluded:?}");
    session.stop().await;
}

#[tokio::test]
async fn references_reach_inheriting_method_and_classmethod_sites_through_lsp() {
    let mut session = Session::start().await;
    let base = "file:///mf-inherited-refs/base.tcl";
    let child = "file:///mf-inherited-refs/child.tcl";
    open(&mut session, &[
        (base, "oo::class create Animal {\n    method speak {} {}\n    classmethod build {} {}\n}\n"),
        (child, "source base.tcl; oo::class create Dog {\n    superclass Animal\n    method run {} { my speak }\n}\nset d [Dog new]\n$d speak\nDog build\n"),
    ]).await;
    let method_refs = references(&mut session, base, (1, 11), false).await;
    assert!(has_location(&method_refs, child, 2), "{method_refs:?}");
    assert!(has_location(&method_refs, child, 5), "{method_refs:?}");
    let class_refs = references(&mut session, base, (2, 16), false).await;
    assert!(has_location(&class_refs, child, 6), "{class_refs:?}");
    let unrelated = references(&mut session, base, (1, 11), false).await;
    assert!(!has_location(&unrelated, child, 6), "{unrelated:?}");
    session.stop().await;
}

#[tokio::test]
async fn consumer_classmethod_references_respect_class_and_namespace_through_lsp() {
    let mut session = Session::start().await;
    let a = "file:///mf-consumer-scope/a.tcl";
    let b = "file:///mf-consumer-scope/b.tcl";
    let consumer = "file:///mf-consumer-scope/consumer.tcl";
    open(&mut session, &[
        (a, "namespace eval ::a {\n    oo::class create Factory {\n        classmethod make {} {}\n    }\n}\n"),
        (b, "namespace eval ::b {\n    oo::class create Factory {\n        classmethod make {} {}\n    }\n}\n"),
        (consumer, "namespace eval ::b {\n    Factory make\n}\n"),
    ]).await;
    let a_refs = references(&mut session, a, (2, 20), true).await;
    assert!(!has_location(&a_refs, consumer, 1), "{a_refs:?}");
    let b_refs = references(&mut session, b, (2, 20), true).await;
    assert!(has_location(&b_refs, consumer, 1), "{b_refs:?}");
    session.stop().await;
}

#[tokio::test]
async fn consumer_inherited_classmethod_dispatch_is_a_reference_through_lsp() {
    let mut session = Session::start().await;
    let base = "file:///mf-classmethod-inherit/base.tcl";
    let consumer = "file:///mf-classmethod-inherit/consumer.tcl";
    open(&mut session, &[
        (base, "oo::class create Factory {\n    classmethod make {} {}\n}\noo::class create SubFactory {\n    superclass Factory\n}\n"),
        (consumer, "SubFactory make\n"),
    ]).await;
    let refs = references(&mut session, base, (1, 16), true).await;
    assert!(has_location(&refs, consumer, 0), "{refs:?}");
    session.stop().await;
}

#[tokio::test]
async fn self_method_consumer_dispatch_is_not_inherited_or_renamed_through_lsp() {
    let mut session = Session::start().await;
    let parent = "file:///mf-selfmethod/parent.tcl";
    let consumer = "file:///mf-selfmethod/consumer.tcl";
    open(&mut session, &[
        (parent, "oo::class create Parent {\n    self method make {} {}\n}\noo::class create Gadget {\n    superclass Parent\n}\n"),
        (consumer, "Parent make\nGadget make\n"),
    ]).await;
    let refs = references(&mut session, parent, (1, 16), true).await;
    assert!(has_location(&refs, consumer, 0), "{refs:?}");
    assert!(!has_location(&refs, consumer, 1), "{refs:?}");
    let edit = rename(&mut session, parent, (1, 16), "build").await;
    let edits = edit_lines(&edit, consumer);
    assert!(edits.contains(&(0, "build".into())), "{edit}");
    assert!(!edits.iter().any(|(line, _)| *line == 1), "{edit}");
    session.stop().await;
}

#[tokio::test]
async fn consumer_dispatch_rejects_instance_methods_and_itcl_class_procs_through_lsp() {
    let mut session = Session::start().await;
    let plain = "file:///mf-false-positive/plain.tcl";
    let plain_consumer = "file:///mf-false-positive/plain-consumer.tcl";
    let itcl = "file:///mf-false-positive/itcl.tcl";
    let itcl_consumer = "file:///mf-false-positive/itcl-consumer.tcl";
    open(
        &mut session,
        &[
            (
                plain,
                "oo::class create Factory {\n    method get {} {}\n}\n",
            ),
            (plain_consumer, "Factory get\n"),
            (
                itcl,
                "itcl::class Factory {\n    proc make {} { return 1 }\n}\n",
            ),
            (itcl_consumer, "Factory make\n"),
        ],
    )
    .await;
    let plain_refs = references(&mut session, plain, (1, 11), true).await;
    assert!(
        !has_location(&plain_refs, plain_consumer, 0),
        "{plain_refs:?}"
    );
    let itcl_refs = references(&mut session, itcl, (1, 10), true).await;
    assert!(!has_location(&itcl_refs, itcl_consumer, 0), "{itcl_refs:?}");
    session.stop().await;
}

#[tokio::test]
async fn references_handler_from_declaration_includes_cross_file_calls_through_lsp() {
    let mut session = Session::start().await;
    let animal = "file:///mf-handler-decl/animal.tcl";
    let dog = "file:///mf-handler-decl/dog.tcl";
    open(&mut session, &[
        (animal, "oo::class create Animal {\n    method speak {} {}\n}\n"),
        (dog, "source animal.tcl; oo::class create Dog {\n    superclass Animal\n    method speak {} {}\n}\nset d [Dog new]\n$d speak\n"),
    ]).await;
    let refs = references(&mut session, animal, (1, 11), true).await;
    assert!(has_location(&refs, animal, 1), "{refs:?}");
    assert!(has_location(&refs, dog, 5), "{refs:?}");
    session.stop().await;
}

#[tokio::test]
async fn references_from_pure_consumer_cursor_find_method_family_through_lsp() {
    let mut session = Session::start().await;
    let animal = "file:///mf-pure-consumer/animal.tcl";
    let main = "file:///mf-pure-consumer/main.tcl";
    open(
        &mut session,
        &[
            (
                animal,
                "oo::class create Animal {\n    method speak {} {}\n}\n",
            ),
            (main, "set a [Animal new]\n$a speak\n"),
        ],
    )
    .await;
    let refs = references(&mut session, main, (1, 4), true).await;
    assert!(has_location(&refs, animal, 1), "{refs:?}");
    assert!(has_location(&refs, main, 1), "{refs:?}");
    let definition = lsp(
        &mut session,
        "textDocument/definition",
        main,
        (1, 4),
        json!({}),
    )
    .await;
    assert_eq!(definition.as_array().unwrap().len(), 1, "{definition}");
    assert_eq!(definition[0]["uri"], animal);
    assert_eq!(definition[0]["range"]["start"]["line"], 1);
    session.stop().await;
}

#[tokio::test]
async fn inherited_method_definition_resolves_across_documents_through_lsp() {
    let mut session = Session::start().await;
    let animal = "file:///mf-inherited-def/animal.tcl";
    let dog = "file:///mf-inherited-def/dog.tcl";
    open(&mut session, &[
        (animal, "oo::class create Animal {\n    method speak {} {}\n}\n"),
        (dog, "source animal.tcl; oo::class create Dog {\n    superclass Animal\n}\nset d [Dog new]\n$d speak\n"),
    ]).await;
    let definition = lsp(
        &mut session,
        "textDocument/definition",
        dog,
        (4, 4),
        json!({}),
    )
    .await;
    assert_eq!(definition.as_array().unwrap().len(), 1, "{definition}");
    assert_eq!(definition[0]["uri"], animal);
    assert_eq!(definition[0]["range"]["start"]["line"], 1);
    session.stop().await;
}

#[tokio::test]
async fn definition_selects_override_dispatch_entry_through_lsp() {
    let mut session = Session::start().await;
    let animal = "file:///mf-dispatch-entry/animal.tcl";
    let dog = "file:///mf-dispatch-entry/dog.tcl";
    let main = "file:///mf-dispatch-entry/main.tcl";
    open(&mut session, &[
        (animal, "oo::class create Animal {\n    method speak {} { return animal }\n}\n"),
        (dog, "source animal.tcl; oo::class create Dog {\n    superclass Animal\n    method speak {} { return dog }\n}\n"),
        (main, "set d [Dog new]\n$d speak\n"),
    ]).await;
    let definition = lsp(
        &mut session,
        "textDocument/definition",
        main,
        (1, 4),
        json!({}),
    )
    .await;
    assert_eq!(definition.as_array().unwrap().len(), 1, "{definition}");
    assert_eq!(definition[0]["uri"], dog);
    assert_eq!(definition[0]["range"]["start"]["line"], 2);
    session.stop().await;
}

#[tokio::test]
async fn definition_refuses_unexported_method_through_lsp() {
    let mut session = Session::start().await;
    let vault = "file:///mf-unexported/vault.tcl";
    let main = "file:///mf-unexported/main.tcl";
    open(
        &mut session,
        &[
            (
                vault,
                "oo::class create Vault {\n    method _secret {} { return hidden }\n}\n",
            ),
            (main, "set v [Vault new]\n$v _secret\n"),
        ],
    )
    .await;
    let definition = lsp(
        &mut session,
        "textDocument/definition",
        main,
        (1, 5),
        json!({}),
    )
    .await;
    assert!(
        definition.is_null() || definition.as_array().is_some_and(Vec::is_empty),
        "{definition}"
    );
    session.stop().await;
}

#[tokio::test]
async fn unresolved_method_reference_query_returns_no_locations() {
    let mut session = Session::start().await;
    let animal = "file:///mf-unrelated-ref/animal.tcl";
    let consumer = "file:///mf-unrelated-ref/consumer.tcl";
    open(
        &mut session,
        &[
            (
                animal,
                "oo::class create Animal {\n    method speak {} {}\n}\n",
            ),
            (consumer, "set a [Animal new]\n$a missingMethod\n"),
        ],
    )
    .await;
    let refs = references(&mut session, consumer, (1, 4), true).await;
    assert!(refs.is_empty(), "{refs:?}");
    session.stop().await;
}
