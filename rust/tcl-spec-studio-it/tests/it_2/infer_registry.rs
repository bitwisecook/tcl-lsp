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

//! What importing a package of procedures proposes: arity, roles, traits,
//! options, subcommands and effects, read from the compiler's own summary of
//! each body, through the public `import_package` and `infer_from_body`.

use serde_json::{Value, json};
use tcl_registry::TclType;
use tcl_registry::side_effects::SideEffectTarget;
use tcl_spec_studio::infer::{Import, Inferred, SourceFile, import_package, infer_from_body};

fn file(text: &str) -> Vec<SourceFile> {
    vec![SourceFile {
        name: "pkg.tcl".to_owned(),
        text: text.to_owned(),
    }]
}

fn find<'a>(import: &'a Import, name: &str) -> &'a Inferred {
    import
        .commands
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| {
            panic!(
                "no draft for {name} in {:?}",
                import.commands.iter().map(|c| &c.name).collect::<Vec<_>>()
            )
        })
}

#[test]
fn imported_procedure_descriptor_keeps_colon_named_namespace_holder() {
    crate::install_surfaces();
    // naming.grammar.shared-written-name-boundaries
    // docs/design/analysis/name-resolution-proofs/shared-written-name-boundaries.md
    // Real analyser/import consumer; no native dispatch or compiler body authority.
    let import = import_package(
        &file("namespace eval : { proc p {} { return OK } }"),
        "tcl9.0",
    );
    let procedure = find(&import, ":::p");
    assert_eq!(procedure.draft["name"], json!(":::p"));
    assert!(!import.commands.iter().any(|row| row.name == "p"));
}

#[test]
fn infers_arity_from_the_parameter_list() {
    crate::install_surfaces();
    let import = import_package(
        &file("proc greet {who {greeting hello}} { return \"$greeting $who\" }"),
        "tcl9.0",
    );
    let greet = find(&import, "greet");
    assert_eq!(greet.draft["arity"]["min"], json!(1));
    assert_eq!(greet.draft["arity"]["max"], json!(2));
}

#[test]
fn a_required_parameter_after_a_defaulted_one_raises_the_minimum() {
    crate::install_surfaces();
    // Tcl binds positionally: `p 1` cannot fill `b` while skipping `a`'s
    // default, so both arguments are required. Counting non-default
    // parameters would wrongly say one.
    let import = import_package(&file("proc p {{a A} b} { return $b }"), "tcl9.0");
    let p = find(&import, "p");
    assert_eq!(p.draft["arity"]["min"], json!(2));
    assert_eq!(p.draft["arity"]["max"], json!(2));
}

#[test]
fn args_is_only_variadic_when_it_is_last() {
    crate::install_surfaces();
    // `args` before another parameter is an ordinary required parameter.
    let import = import_package(&file("proc f {args value} { return $value }"), "tcl9.0");
    let f = find(&import, "f");
    assert_eq!(f.draft["arity"]["min"], json!(2));
    assert_eq!(f.draft["arity"]["max"], json!(2));
    assert_eq!(
        f.draft["forms"][0]["synopsis"],
        json!("f args value"),
        "a non-trailing `args` must not render as variadic"
    );
}

#[test]
fn a_trailing_args_makes_the_command_variadic() {
    crate::install_surfaces();
    let import = import_package(
        &file("proc collect {first args} { return $args }"),
        "tcl9.0",
    );
    let collect = find(&import, "collect");
    assert_eq!(collect.draft["arity"]["min"], json!(1));
    assert_eq!(collect.draft["arity"]["max"], Value::Null);
}

#[test]
fn an_upvar_written_parameter_becomes_a_var_write_role() {
    crate::install_surfaces();
    let import = import_package(
        &file("proc store {varName value} { upvar 1 $varName v; set v $value }"),
        "tcl9.0",
    );
    let store = find(&import, "store");
    let roles = store.draft["arg_roles"].as_array().expect("roles inferred");
    assert!(
        roles
            .iter()
            .any(|r| r["index"] == json!(0) && r["role"] == json!("VarWrite")),
        "expected a VarWrite role at index 0, got {roles:?}"
    );
    assert!(
        store.notes.iter().any(|n| n.contains("upvar")),
        "the evidence should name the upvar: {:?}",
        store.notes
    );
}

#[test]
fn an_evaluated_parameter_becomes_a_body_role_and_a_barrier() {
    crate::install_surfaces();
    let import = import_package(&file("proc run {script} { uplevel 1 $script }"), "tcl9.0");
    let run = find(&import, "run");
    let roles = run.draft["arg_roles"].as_array().expect("roles inferred");
    assert!(
        roles
            .iter()
            .any(|r| r["index"] == json!(0) && r["role"] == json!("Body")),
        "expected a Body role at index 0, got {roles:?}"
    );
    let traits = run.draft["traits"].as_array().expect("traits inferred");
    assert!(traits.contains(&json!("EVALUATES_CODE")), "{traits:?}");
}

#[test]
fn the_synopsis_marks_optional_and_variadic_parameters() {
    crate::install_surfaces();
    let import = import_package(&file("proc f {a {b 1} args} { return $a }"), "tcl9.0");
    let f = find(&import, "f");
    assert_eq!(f.draft["forms"][0]["synopsis"], json!("f a ?b? ?arg ...?"));
}

#[test]
fn package_provide_gates_every_command_it_defines() {
    crate::install_surfaces();
    let import = import_package(
        &file("package provide mypkg 1.2\nproc mypkg::go {} { return 1 }"),
        "tcl9.0",
    );
    assert_eq!(import.package.as_deref(), Some("mypkg"));
    let go = find(&import, "mypkg::go");
    assert_eq!(go.draft["required_package"], json!("mypkg"));
    assert_eq!(go.draft["introduced_version"], json!("1.2"));
}

#[test]
fn each_note_is_recorded_once() {
    crate::install_surfaces();
    let import = import_package(&file("proc f {a} { return $a }"), "tcl9.0");
    let f = find(&import, "f");
    let mut seen = f.notes.clone();
    seen.sort();
    let before = seen.len();
    seen.dedup();
    assert_eq!(before, seen.len(), "duplicated evidence: {:?}", f.notes);
}

#[test]
fn only_proved_option_arity_reaches_an_imported_draft() {
    crate::install_surfaces();
    let source = file(
        r"
        proc inert {args} {
            foreach opt $args {
                switch -- $opt {
                    -text {set result {lindex arbitrary}}
                    -comment {set result yes; # incr x
                    }
                    -lookup {set result [lindex $args 1]}
                }
            }
            return $result
        }
        proc with_value {opt value} {switch -- $opt {-width {return $value}}}
        proc flag {opt} {switch -- $opt {-quiet {return yes}}}
        proc unrelated {opt value} {switch -- $opt {-x {return literal}}}
        proc optional {opt {value x}} {switch -- $opt {-x {return $value}}}
        proc rebound {opt value} {set opt -x; switch -- $opt {-x {return $value}}}
    ",
    );
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let imported = import_package(&source, dialect);
        let inert = find(&imported, "inert");
        assert_eq!(inert.draft["options"], json!([]), "{dialect}");
        for word in ["-text", "-comment", "-lookup"] {
            assert!(
                inert.notes.iter().any(|n| n.contains(word)),
                "{dialect} {word}"
            );
        }
        for name in ["unrelated", "optional", "rebound"] {
            assert_eq!(
                find(&imported, name).draft["options"],
                json!([]),
                "{dialect} {name}"
            );
        }
        let value = &find(&imported, "with_value").draft["options"][0];
        assert_eq!(value["name"], json!("-width"), "{dialect}");
        assert_eq!(value["value"]["arity"]["kind"], json!("One"), "{dialect}");
        let flag = &find(&imported, "flag").draft["options"][0];
        assert_eq!(flag["name"], json!("-quiet"), "{dialect}");
        assert_eq!(flag["value"], Value::Null, "{dialect}");
    }
}

#[test]
fn imported_if_options_require_a_fixed_comparison_with_a_parameter() {
    crate::install_surfaces();
    let import = import_package(
        &file(
            r#"
        proc p {x} {
            if {$x && [string equal "two -bogus flags" "no"]} {return}
            if {$local eq "-local"} {return}
            if {$x eq "-left" || {-right} ne ${x}} {return}
            if {$x eq "-$other"} {return}
        }
    "#,
        ),
        "tcl9.1",
    );
    let options = find(&import, "p").draft["options"].as_array().unwrap();
    let names: Vec<_> = options
        .iter()
        .filter_map(|option| option["name"].as_str())
        .collect();
    assert_eq!(names, ["-left", "-right"]);
}

/// What a body states about the command it implements is read from the
/// compiler's own summary of it, never from a name: whether it is free of
/// side effects, the state it touches outside its frame, the type it answers
/// and the parameters it calls.
#[test]
fn a_bodys_effects_answer_and_callbacks_are_read_from_the_summary() {
    crate::install_surfaces();
    let tidy = infer_from_body("x", "expr {$x * 2}", "tcl9.0");
    assert!(tidy.pure, "{tidy:?}");
    assert!(tidy.side_effects.is_empty(), "{tidy:?}");

    let constant = infer_from_body("x", "return 1", "tcl9.0");
    assert_eq!(constant.return_type, Some(TclType::Int), "{constant:?}");

    let writes = infer_from_body("x", "set ::seen $x", "tcl9.0");
    assert!(!writes.pure, "{writes:?}");
    assert!(
        writes
            .side_effects
            .iter()
            .any(|effect| effect.target == SideEffectTarget::Variable && effect.writes),
        "{writes:?}"
    );

    let reads = infer_from_body("x", "return [set ::seen]", "tcl9.0");
    assert!(
        reads
            .side_effects
            .iter()
            .any(|effect| effect.target == SideEffectTarget::Variable
                && effect.reads
                && !effect.writes),
        "{reads:?}"
    );

    // A global read is a read of state outside the frame, by
    // substitution or by the command form, as a statement or nested
    // (#2332).
    for body in [
        "return $::seen",
        "return $::ns::v",
        "global g; return $g",
        "set ::seen",
        "set y [set ::seen]",
    ] {
        let substituted = infer_from_body("x", body, "tcl9.0");
        assert!(!substituted.pure, "{body}: {substituted:?}");
        assert!(
            substituted
                .side_effects
                .iter()
                .any(|effect| effect.target == SideEffectTarget::Variable
                    && effect.reads
                    && !effect.writes),
            "{body}: {substituted:?}"
        );
    }

    let calls = infer_from_body("cb x", "$cb [$cb $x]", "tcl9.0");
    assert_eq!(calls.callback_slots, vec![0], "{calls:?}");
    assert!(
        !calls.pure,
        "a call the summary cannot read is not pure: {calls:?}"
    );

    let prints = infer_from_body("x", "puts $x", "tcl9.0");
    assert!(!prints.pure, "{prints:?}");

    let unknown = infer_from_body("x", "frobnicate $x", "tcl9.0");
    assert!(!unknown.pure, "{unknown:?}");
    assert!(
        unknown
            .side_effects
            .iter()
            .any(|effect| effect.target == SideEffectTarget::Unknown && effect.writes),
        "state the analysis cannot name is a row of its own: {unknown:?}"
    );

    // A name the parameter list does not bind is not the frame's.
    let reaches = infer_from_body("x", "upvar 1 $x y; set y 1", "tcl9.0");
    assert!(!reaches.pure, "{reaches:?}");
}

/// An import carries them onto the draft as proposals, each with its line
/// of evidence, and states nothing a command's own body does not show.
#[test]
fn an_import_carries_the_bodys_facts_as_proposals() {
    crate::install_surfaces();
    // `proc demo::answer` needs its namespace first: without the
    // `namespace eval`, Tcl 8.4.20, 8.6.18 and 9.0.4 all answer `can't
    // create procedure "demo::answer": unknown namespace`.
    let import = import_package(
        &file(
            "package provide demo 1.0\n\
             namespace eval demo {}\n\
             proc demo::answer {x} { return 42 }\n\
             proc demo::note {x} { set ::last $x }\n\
             proc demo::twice {cb x} { $cb [$cb $x] }\n",
        ),
        "tcl9.0",
    );
    let answer = find(&import, "demo::answer");
    assert_eq!(answer.draft["return_type"], json!("Int"));
    assert!(
        answer
            .notes
            .iter()
            .any(|note| note.starts_with("looks pure")),
        "{:?}",
        answer.notes
    );
    assert!(
        answer
            .notes
            .iter()
            .any(|note| note.starts_with("proposed `return_type Int`")),
        "{:?}",
        answer.notes
    );

    let note = find(&import, "demo::note");
    let rows = note.draft["side_effects"].as_array().expect("rows");
    assert!(
        rows.iter()
            .any(|row| row["target"] == json!("Variable") && row["writes"] == json!(true)),
        "{rows:?}"
    );
    assert!(
        !note.notes.iter().any(|note| note.starts_with("looks pure")),
        "a body that writes a global is not read as pure"
    );

    let twice = find(&import, "demo::twice");
    assert!(
        twice
            .notes
            .iter()
            .any(|note| note.contains("invokes parameter(s) 0")),
        "{:?}",
        twice.notes
    );
}

#[test]
fn a_file_with_no_procs_is_reported_rather_than_dropped() {
    crate::install_surfaces();
    let import = import_package(&file("set x 1"), "tcl9.0");
    assert!(import.commands.is_empty());
    assert!(import.warnings.iter().any(|w| w.contains("no `proc`")));
}

#[test]
fn original_body_facts_keep_ids_when_presentation_names_collide() {
    crate::install_surfaces();
    // Two procedures that read the same unqualified are two commands with
    // their own facts: one is pure and answers an integer, one writes a global.
    let import = import_package(
        &file(
            "namespace eval a {}\nnamespace eval b {}\n\
             proc a::p {} {return 42}\nproc b::p {} {set ::seen 1}\n",
        ),
        "tcl9.0",
    );
    let a = find(&import, "a::p");
    let b = find(&import, "b::p");
    assert_eq!(a.draft["return_type"], json!("Int"), "{:?}", a.notes);
    assert!(a.notes.iter().any(|note| note.starts_with("looks pure")));
    assert_ne!(b.draft["return_type"], json!("Int"), "{:?}", b.notes);
    assert!(!b.notes.iter().any(|note| note.starts_with("looks pure")));
    let rows = b.draft["side_effects"].as_array().expect("rows");
    assert!(
        rows.iter()
            .any(|row| row["target"] == json!("Variable") && row["writes"] == json!(true)),
        "{rows:?}"
    );
}

/// A body is read from the procedure's own source text: nested closers and
/// `${literal}` reference data inside it do not end it early or count as a read,
/// in every dialect.
#[test]
fn imported_body_values_keep_nested_closers_and_literal_reference_data() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let pure = import_package(&file("proc p {} {return {${literal}}}"), dialect);
        let procedure = find(&pure, "p");
        assert!(
            procedure
                .notes
                .iter()
                .any(|note| note.starts_with("looks pure")),
            "{dialect}: {:?}",
            procedure.notes
        );
        assert_eq!(procedure.draft["return_type"], json!("String"), "{dialect}");
        let empty = import_package(&file("proc p {mode args} {}"), dialect);
        assert_eq!(
            find(&empty, "p").draft["subcommands"],
            json!([]),
            "{dialect}"
        );
        for source in [
            "proc p {mode args} {switch -- $mode {alpha {} beta {}}}",
            "proc p {mode args} {switch -- $mode {alpha {return {${literal}}} beta {}}}",
        ] {
            let import = import_package(&file(source), dialect);
            let procedure = import.commands.iter().find(|row| row.name == "p").unwrap();
            assert_eq!(
                procedure.draft["subcommands"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|row| row["name"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                ["alpha", "beta"],
                "{dialect}/{source}"
            );
        }
    }
}

/// A body that is not a literal word of the declaration is not read: the
/// procedure is still imported, but no fact is proposed from a body the source
/// does not state.
#[test]
fn original_body_values_refuse_changed_or_unavailable_declaration_owners() {
    crate::install_surfaces();
    let import = import_package(&file("set body {return VALUE}; proc p {} $body"), "tcl9.0");
    for row in &import.commands {
        assert!(
            !row.notes.iter().any(|note| note.starts_with("looks pure")),
            "{}: {:?}",
            row.name,
            row.notes
        );
        assert!(
            row.draft["return_type"].is_null() || row.draft["return_type"] == json!("Unknown"),
            "{}: {:?}",
            row.name,
            row.draft["return_type"]
        );
    }
}
