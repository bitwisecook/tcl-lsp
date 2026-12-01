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

//! The Test tab's engine against the live registry: a pack is installed over the
//! shipped commands, a sample is analysed with it, and every word is explained
//! from the spec field that produced it.

use serde_json::json;
use tcl_spec_studio::sample::Bench;
use tcl_spec_studio::store::{Builtins, PackStore, Resolution};

const PACK: &str = "speclib demo 1.0 {\n\
                    command greet {\n\
                    \x20   arity 1..2\n\
                    \x20   hover {\n\
                    \x20       summary {Say hello to someone.}\n\
                    \x20   }\n\
                    \x20   arg 0 -role Name\n\
                    \x20   option -loud -detail {Shout it.}\n\
                    }\n\
                    command withbody {\n\
                    \x20   arity 1\n\
                    \x20   arg 0 -role Body\n\
                    }\n\
                    }\n";

fn bench_on(pack: &str, body: impl FnOnce(&Bench<'_>)) {
    let store = PackStore::from_source(pack);
    let merged = Resolution::new(Builtins::for_dialect("tcl9.0"), &store);
    let bench = Bench::new(&merged);
    body(&bench);
}

#[test]
fn the_pack_is_installed_into_the_registry_the_analyser_reads() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        assert!(
            bench.registry().get("greet").is_some(),
            "the pack's command must be in the merged registry"
        );
        // And the shipped commands are all still there.
        assert!(bench.registry().get("lappend").is_some());
    });
}

#[test]
fn a_call_into_the_pack_is_not_an_unknown_command() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let report = bench.analyse("greet world\n");
        let diagnostics = report["diagnostics"].as_array().expect("diagnostics");
        assert!(
            !diagnostics.iter().any(|d| d["code"] == json!("W123")),
            "a pack command must not report as unknown: {diagnostics:?}"
        );
        assert_eq!(report["summary"]["pack_calls"], json!(1));
        assert_eq!(report["summary"]["unknown_commands"], json!(0));
    });
}

#[test]
fn a_call_that_breaks_the_packs_arity_is_reported() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let report = bench.analyse("greet a b c\n");
        let diagnostics = report["diagnostics"].as_array().expect("diagnostics");
        assert!(
            diagnostics
                .iter()
                .any(|d| d["message"].as_str().is_some_and(|m| m.contains("greet"))),
            "the pack's own arity must be enforced: {diagnostics:?}"
        );
    });
}

#[test]
fn an_unknown_command_is_still_unknown() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let report = bench.analyse("notacommand 1\n");
        assert_eq!(report["summary"]["unknown_commands"], json!(1));
    });
}

#[test]
fn a_word_reports_the_spec_field_that_produced_it() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let sample = "greet -loud world\n";
        let report = bench.analyse(sample);
        let tokens = report["tokens"].as_array().expect("tokens");
        let head = &tokens[0];
        assert_eq!(head["kind"], json!("command"));
        assert_eq!(head["origin"], json!("pack"));

        let option = &tokens[1];
        assert_eq!(option["text"], json!("-loud"));
        assert_eq!(option["kind"], json!("option"));
        assert_eq!(option["field"], json!("options"));

        // Positions are counted over the words as written, options
        // included — so with `-loud` present the declared role at index 0
        // lands on the flag, and the tab shows exactly that rather than
        // what the author hoped. Without it, the role is where it reads.
        let report = bench.analyse("greet world\n");
        let tokens = report["tokens"].as_array().expect("tokens");
        let value = &tokens[1];
        assert_eq!(value["text"], json!("world"));
        assert_eq!(value["field"], json!("arg_roles"));
        let roles: Vec<&str> = value["roles"]
            .as_array()
            .expect("roles")
            .iter()
            .filter_map(|r| r["role"].as_str())
            .collect();
        assert!(roles.contains(&"Name"), "{roles:?}");
    });
}

#[test]
fn inspecting_a_word_names_the_resolved_spec_and_its_origin() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let sample = "greet world\n";
        let view = bench.inspect(sample, 0).expect("the head word");
        assert_eq!(view["spec"]["name"], json!("greet"));
        assert_eq!(view["spec"]["origin"], json!("pack"));
        assert_eq!(view["spec"]["arity"], json!("1..2"));
        assert_eq!(view["spec"]["summary"], json!("Say hello to someone."));
        assert!(view["editable"].as_bool().expect("editable flag"));

        let view = bench.inspect(sample, 7).expect("the argument word");
        assert_eq!(view["word"]["text"], json!("world"));
        assert_eq!(view["role"]["field"], json!("arg_roles"));
    });
}

#[test]
fn a_body_argument_is_walked_into() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let report = bench.analyse("withbody { greet inner }\n");
        let tokens = report["tokens"].as_array().expect("tokens");
        let inner: Vec<&str> = tokens
            .iter()
            .filter(|t| t["depth"] == json!(1))
            .filter_map(|t| t["text"].as_str())
            .collect();
        assert_eq!(
            inner,
            vec!["greet", "inner"],
            "the pack's declared body must be walked into: {tokens:?}"
        );
    });
}

#[test]
fn a_shipped_body_argument_is_walked_into_too() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let report = bench.analyse("proc p {} {\n    greet you\n}\n");
        let tokens = report["tokens"].as_array().expect("tokens");
        assert!(
            tokens
                .iter()
                .any(|t| t["text"] == json!("greet") && t["depth"] == json!(1)),
            "{tokens:?}"
        );
    });
}

#[test]
fn computed_selectors_and_expansion_keep_source_roles_unknown() {
    crate::install_surfaces();
    // Implementation contract: naming.studio.source-word-role-projection
    // docs/design/analysis/name-resolution-proofs/studio-source-word-role-projection.md

    bench_on(PACK, |bench| {
        for sample in [
            "dict $member key value",
            "proc {*}$definitions { greet hidden }",
        ] {
            let report = bench.analyse(sample);
            assert!(
                report["tokens"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|word| word["index"] != json!(0))
                    .all(|word| word["roles"] == json!([])),
                "{sample}: {report}"
            );
            assert!(
                !report["tokens"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|word| word["depth"] == json!(1)),
                "{sample}: {report}"
            );
        }
        let report = bench.analyse("$command { greet hidden }");
        assert_eq!(report["summary"]["unknown_commands"], json!(1));
        assert!(
            report["tokens"]
                .as_array()
                .unwrap()
                .iter()
                .all(|word| word["kind"] == json!("unknown"))
        );
    });
}

#[test]
fn literal_escapes_and_dynamic_value_words_share_the_registry_owner() {
    crate::install_surfaces();
    // Implementation contract: naming.studio.source-word-role-projection
    // docs/design/analysis/name-resolution-proofs/studio-source-word-role-projection.md

    bench_on(PACK, |bench| {
        let view = bench.inspect("di\\x63t {get} $value key", 10).unwrap();
        assert_eq!(view["call"]["resolved"], json!(true));
        assert_eq!(view["subcommand"]["name"], json!("get"));
        let report = bench.analyse("proc p $parameters { greet inner }");
        assert!(
            report["tokens"]
                .as_array()
                .unwrap()
                .iter()
                .any(|word| word["text"] == json!("greet") && word["depth"] == json!(1))
        );
        let rebuilt = report["render"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<String>();
        assert_eq!(rebuilt, "proc p $parameters { greet inner }");
    });
}

#[test]
fn the_render_chunks_reassemble_the_sample_exactly() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let sample = "greet «wörld»\nproc p {} {\n    greet x\n}\n";
        let report = bench.analyse(sample);
        let rebuilt: String = report["render"]
            .as_array()
            .expect("render")
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect();
        assert_eq!(rebuilt, sample);
    });
}

/// A body's own statements must be rendered as their own chunks, not
/// swallowed by the braced word that holds them.
#[test]
fn a_nested_statement_gets_its_own_render_chunk() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let sample = "withbody {\n    greet inner\n}\n";
        let report = bench.analyse(sample);
        let tokens = report["tokens"].as_array().expect("tokens");
        let chunks = report["render"].as_array().expect("render");
        let inner = tokens
            .iter()
            .position(|t| t["text"] == json!("greet") && t["depth"] == json!(1))
            .expect("the nested call is a token");
        assert!(
            chunks.iter().any(|c| c["token"] == json!(inner)),
            "the nested word must be clickable in its own right: {chunks:?}"
        );
        let rebuilt: String = chunks.iter().filter_map(|c| c["text"].as_str()).collect();
        assert_eq!(rebuilt, sample);
        // And the body word still owns its braces, so clicking one explains
        // why the argument is a script at all.
        let body = tokens
            .iter()
            .position(|t| t["index"] == json!(1) && t["depth"] == json!(0))
            .expect("the body word");
        assert!(
            chunks.iter().any(|c| {
                c["token"] == json!(body) && c["text"].as_str().is_some_and(|t| t.starts_with('{'))
            }),
            "{chunks:?}"
        );
    });
}

#[test]
fn a_shipped_command_reports_its_own_declaration() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        // `set x 1` selects the write form, whose role table pins the
        // name; `read` computes its roles from the invocation, and the
        // report says so rather than pointing at a table that is not there.
        for (source, role, field) in [
            ("set x 1\n", "VarWrite", "arg_roles"),
            ("read stdin 5\n", "Channel", "arg_role_resolver"),
        ] {
            let report = bench.analyse(source);
            let tokens = report["tokens"].as_array().expect("tokens");
            assert_eq!(tokens[0]["origin"], json!("builtin"), "{source}");
            let roles: Vec<&str> = tokens[1]["roles"]
                .as_array()
                .expect("roles")
                .iter()
                .filter_map(|r| r["role"].as_str())
                .collect();
            assert_eq!(roles, [role], "{source}");
            assert_eq!(tokens[1]["field"], json!(field), "{source}");
        }
    });
}

#[test]
fn a_subcommand_word_is_named_as_one() {
    crate::install_surfaces();
    bench_on(PACK, |bench| {
        let report = bench.analyse("string length abc\n");
        let tokens = report["tokens"].as_array().expect("tokens");
        assert_eq!(tokens[1]["text"], json!("length"));
        assert_eq!(tokens[1]["kind"], json!("subcommand"));
        assert_eq!(tokens[1]["field"], json!("subcommands"));
    });
}

#[test]
fn an_empty_pack_analyses_against_the_plain_registry() {
    crate::install_surfaces();
    bench_on("speclib empty 1.0 {\n}\n", |bench| {
        let report = bench.analyse("set x 1\n");
        assert_eq!(report["installed"], json!(false));
        assert_eq!(report["summary"]["unknown_commands"], json!(0));
    });
}

#[test]
fn a_shadowed_declaration_resolves_to_the_shipped_spec() {
    crate::install_surfaces();
    // No `-override`, so the shipped `lsort` is what an editor uses — and
    // the Test tab has to say so rather than showing the pack's.
    bench_on(
        "speclib demo 1.0 {\ncommand lsort {\n    arity 9\n}\n}\n",
        |bench| {
            let view = bench.inspect("lsort {a b}\n", 0).expect("the head word");
            assert_eq!(view["spec"]["origin"], json!("shadowed"));
            assert_ne!(view["spec"]["arity"], json!("9"));
        },
    );
}

#[test]
fn sample_call_uses_actual_descriptor_and_preserves_the_original_prefix() {
    crate::install_surfaces();
    let pack = "speclib demo 1.0 {command {odd name} {arity 2}}";
    let store = PackStore::from_source(pack);
    let resolution = Resolution::new(Builtins::for_dialect("tcl8.6"), &store);
    let sample = "# keep exact source\nset original {🙂};";
    let result = resolution.sample_call_source("odd name", sample).unwrap();
    let source = result["source"].as_str().unwrap();
    assert!(source.starts_with(sample));
    assert_eq!(result["sample_source"], sample);
    assert_eq!(result["pack_source"], pack);
    assert_eq!(result["minimum_arguments"], 2);
    let call = result["call_source"].as_str().unwrap();
    let config = tcl_lexer::LexerConfig::for_profile(Some(
        tcl_spec_studio::environment::profile_for_dialect("tcl8.6"),
    ));
    let image = tcl_lexer::SourceImage::document(call);
    let plan = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(call.len()).unwrap()),
        config,
    )
    .unwrap();
    assert_eq!(plan.commands.len(), 1);
    assert_eq!(plan.commands[0].words.len(), 3);
    assert_eq!(
        tcl_syntax::word_rules::original_static_word_unicode_value(&plan.commands[0].words[0])
            .unwrap(),
        b"odd name"
    );
    assert!(resolution.sample_call_source("missing", sample).is_none());
    assert!(
        resolution
            .sample_call_source("odd name", "set incomplete {")
            .is_none()
    );
    assert!(
        resolution
            .sample_call_source("odd name", "# continued \\\n")
            .is_none()
    );
}

/// The sample is read as written, a leading byte-order mark and a body that
/// starts with one included: every word's span is a slice of the sample, the
/// body's own statement is a word of its own, and the render chunks give the
/// sample back, in every dialect.
#[test]
fn original_sample_walk_keeps_actual_input_body_purpose_and_word_geometry() {
    crate::install_surfaces();
    // naming.studio.source-word-role-projection
    // docs/design/analysis/name-resolution-proofs/studio-source-word-role-projection.md
    let sample = "\u{feff}greet root\nwithbody {\u{feff}greet ${a{b}}}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let store = PackStore::from_source(PACK);
        let merged = Resolution::new(Builtins::for_dialect(dialect), &store);
        let bench = Bench::new(&merged);
        let report = bench.analyse(sample);
        assert_eq!(report["source_available"], json!(true), "{dialect}");
        let tokens = report["tokens"].as_array().expect("tokens");
        let root = tokens
            .iter()
            .find(|word| word["depth"] == json!(0) && word["index"] == json!(0))
            .expect("the first command");
        // The leading mark is skipped or kept as content as the dialect says;
        // either way the command is the pack's `greet`.
        let command = root["command"].as_str().expect("command");
        assert_eq!(command.trim_start_matches('\u{feff}'), "greet", "{dialect}");
        if dialect == "tcl9.0" {
            assert_eq!(command, "greet");
        }
        // A kept mark makes a different name, which no registry knows.
        let origin = if command.starts_with('\u{feff}') {
            "unknown"
        } else {
            "pack"
        };
        assert_eq!(root["origin"], json!(origin), "{dialect}");
        let child = tokens
            .iter()
            .find(|word| word["depth"] == json!(1) && word["index"] == json!(0))
            .expect("the body's own statement");
        assert_eq!(child["command"], json!("\u{feff}greet"), "{dialect}");
        assert_eq!(
            child["start"]
                .as_u64()
                .map(|start| usize::try_from(start).unwrap()),
            sample.find("\u{feff}greet ${")
        );
        for word in tokens {
            let start = usize::try_from(word["start"].as_u64().expect("start")).unwrap();
            let end = usize::try_from(word["end"].as_u64().expect("end")).unwrap();
            assert_eq!(word["text"], json!(&sample[start..end]), "{dialect}");
        }
        let rebuilt: String = report["render"]
            .as_array()
            .expect("render")
            .iter()
            .filter_map(|chunk| chunk["text"].as_str())
            .collect();
        assert_eq!(rebuilt, sample, "{dialect}");
    }
}
