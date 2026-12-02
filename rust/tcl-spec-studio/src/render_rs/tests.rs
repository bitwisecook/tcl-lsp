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
use tcl_dialect::model::SpecSurface;

/// A draft that is nothing but a name — all these tests read is the stem.
fn named_draft(name: &str) -> (String, Draft) {
    let mut draft = draft::default_command_draft();
    draft.insert("name".to_owned(), serde_json::json!(name));
    (name.to_owned(), draft)
}

/// A Tcl body is rendered as the `const` call that builds it, and its author's
/// `-evaluate` as the `.evaluated()` that carries the assertion; a spelling that
/// does not read renders nothing.
#[test]
fn a_tcl_body_backing_is_rendered_with_its_authors_assertion() {
    let rendered = |spelling: &str| runtime_backing_expr(&serde_json::json!(spelling));
    assert_eq!(rendered("none").as_deref(), Some("RuntimeBacking::None"));
    assert_eq!(
        rendered("tcl-body {-pack-text {proc p {} {}}}").as_deref(),
        Some("RuntimeBacking::pack_text(\"proc p {} {}\")")
    );
    assert_eq!(
        rendered("tcl-body {-pack-text {proc p {} {}} -evaluate}").as_deref(),
        Some("RuntimeBacking::pack_text(\"proc p {} {}\").evaluated()")
    );
    assert_eq!(
        rendered("tcl-body {-package-source lib/a.tcl}").as_deref(),
        Some("RuntimeBacking::package_source(\"lib/a.tcl\")")
    );
    assert_eq!(
        rendered("tcl-body {-evaluate -package-source lib/a.tcl}").as_deref(),
        Some("RuntimeBacking::package_source(\"lib/a.tcl\").evaluated()")
    );
    assert_eq!(rendered("tcl-body {-evaluate}"), None);
}

use serde_json::json;
use tcl_registry::arg_role::ArgRole;
use tcl_registry::arity::Arity;
use tcl_registry::deprecation::{
    DeprecationFixContext, DeprecationFixHook, DeprecationFixPlan, DeprecationFixSafety,
};
use tcl_registry::lifecycle::Lifecycle;
use tcl_registry::representation::RepresentationEffect;
use tcl_registry::spec::{CommandSpec, OptionRelation, SubCommand};
use tcl_registry::traits::Traits;
use tcl_registry::types::TclType;

#[test]
fn renders_the_copyright_banner_and_spec_shell() {
    let mut draft = draft::default_command_draft();
    draft.insert("name".into(), json!("mycmd"));
    let out = render(&draft);
    assert!(out.starts_with("// tcl-lsp — a language server and toolchain for Tcl\n"));
    assert!(out.contains("// SPDX-License-Identifier: AGPL-3.0-or-later"));
    assert!(out.contains("use tcl_registry::prelude::*;"));
    assert!(out.contains("pub fn spec() -> CommandSpec {"));
    assert!(out.contains("name: \"mycmd\","));
    assert!(out.contains("..CommandSpec::DEFAULT"));
}

#[test]
fn omits_fields_left_at_their_default() {
    let mut d = draft::default_command_draft();
    d.insert("name".into(), json!("mycmd"));
    let out = render(&d);
    assert!(!out.contains("warn_missing_import"));
    assert!(!out.contains("body_kind"));
    assert!(!out.contains("unsafe_command"));
}

#[test]
fn round_trips_a_real_registry_spec() {
    let spec = CommandSpec {
        name: "lappend",
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        traits: Traits::BYTE_COMPILED | Traits::FIRST_ARG_VARNAME,
        arity: Arity::at_least(1),
        arg_roles: &[(0, ArgRole::VarWrite)],
        assigns_variable_at: Some(0),
        return_type: Some(TclType::List),
        ..CommandSpec::DEFAULT
    };
    let out = render(&draft::from_command_spec(&spec));
    assert!(out.contains("name: \"lappend\","));
    assert!(out.contains("arity: Arity::at_least(1),"));
    assert!(out.contains("arg_roles: &[(0, ArgRole::VarWrite)],"));
    assert!(out.contains("assigns_variable_at: Some(0),"));
    assert!(out.contains("return_type: Some(TclType::List),"));
    assert!(
        out.contains("traits: Traits::BYTE_COMPILED.union(Traits::FIRST_ARG_VARNAME),"),
        "a `|` chain is not const-evaluable inside the hoisted tables:\n{out}"
    );
    assert!(
        out.contains("surface![SpecSurface::ALL_TCL, SpecSurface::IRULES]"),
        "dialect aggregates should read like the hand-written specs:\n{out}"
    );
}

#[test]
fn renders_option_timing_and_object_method_prefix_policy() {
    static VALIDATION: &[tcl_registry::CallbackTaintInput] =
        &[tcl_registry::CallbackTaintInput::TK_PROPOSED_VALUE];
    static OPTIONS: &[tcl_registry::hover::OptionSpec] = &[
        tcl_registry::hover::OptionSpec {
            name: "-command",
            value: tcl_registry::hover::OptionValue::deferred_tainted_script(VALIDATION),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
        tcl_registry::hover::OptionSpec {
            name: "-textvariable",
            value: tcl_registry::hover::OptionValue::user_input_var(),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
        tcl_registry::hover::OptionSpec {
            name: "-remove",
            value: tcl_registry::hover::OptionValue::Takes(tcl_registry::hover::OptionArg {
                role: tcl_registry::ArgRole::CommandPrefix,
                script_timing: tcl_registry::hover::ScriptTiming::ReferenceOnly,
                hint: "prefix",
                ..tcl_registry::hover::OptionArg::DEFAULT
            }),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
    ];
    static CLASS: tcl_registry::spec::ObjectClassSpec = tcl_registry::spec::ObjectClassSpec {
        class_name: "probe",
        instance_methods: &[],
        superclasses: &[],
        allow_unknown_methods: false,
        method_prefix_matching: tcl_registry::abbrev::PrefixMatching::Enabled,
    };
    let spec = CommandSpec {
        name: "probe",
        options: OPTIONS,
        object_class: Some(&CLASS),
        ..CommandSpec::DEFAULT
    };

    let out = render(&draft::from_command_spec(&spec));
    assert!(
        out.contains("script_timing: ScriptTiming::Deferred,"),
        "{out}"
    );
    assert!(
        out.contains("script_timing: ScriptTiming::ReferenceOnly,"),
        "{out}"
    );
    assert!(
        out.contains("callback_taint_inputs: &[CallbackTaintInput::TK_PROPOSED_VALUE],"),
        "{out}"
    );
    assert!(
        out.contains("variable_scope: VariableScope::Global,"),
        "{out}"
    );
    assert!(
        out.contains("method_prefix_matching: PrefixMatching::Enabled,"),
        "{out}"
    );
}

#[test]
fn notes_a_field_it_could_not_recover() {
    fn resolver(_args: &[&str]) -> Vec<(u8, ArgRole)> {
        Vec::new()
    }
    let spec = CommandSpec {
        name: "if",
        arg_role_resolver: Some(resolver),
        ..CommandSpec::DEFAULT
    };
    let out = render(&draft::from_command_spec(&spec));
    assert!(out.contains("// TODO: `arg_role_resolver` is set on the source command"));
}

#[test]
fn a_supplied_rust_expression_is_emitted_verbatim() {
    let mut d = draft::default_command_draft();
    d.insert("name".into(), json!("if"));
    d.insert("arg_role_resolver".into(), json!("resolve_if_roles"));
    d.insert(
        "script_timing_resolver".into(),
        json!("Some(resolve_if_timing)"),
    );
    d.insert(
        "event_requirement_forms".into(),
        json!("&[FIX_TAG_GET_FORM]"),
    );
    d.insert("data_collection".into(), json!("Some(HTTP_COLLECT)"));
    d.insert(
        "side_switch_target".into(),
        json!("Some(SideSwitchTarget::Client)"),
    );
    d.insert(
        "event_handler_priority".into(),
        json!("Some(BIGIP_EVENT_HANDLER_PRIORITY)"),
    );
    let out = render(&d);
    assert!(out.contains("arg_role_resolver: resolve_if_roles,"));
    assert!(
        out.contains("script_timing_resolver: Some(resolve_if_timing),"),
        "{out}"
    );
    assert!(out.contains("event_requirement_forms: &[FIX_TAG_GET_FORM],"));
    assert!(out.contains("data_collection: Some(HTTP_COLLECT),"));
    assert!(out.contains("side_switch_target: Some(SideSwitchTarget::Client),"));
    assert!(out.contains("event_handler_priority: Some(BIGIP_EVENT_HANDLER_PRIORITY),"));
}

#[test]
fn renders_tk_geometry_from_the_structured_draft() {
    let mut draft = draft::default_command_draft();
    draft.insert("name".into(), json!("layout"));
    draft.insert(
        "tk_geometry".into(),
        json!({
            "container_policy": "Independent",
            "container_option": "-inside",
            "direct_form": false,
            "placement_subcommand": "arrange",
            "release_subcommands": ["release", "unmanage"],
        }),
    );

    let out = render(&draft);
    assert!(
        out.contains("tk_geometry: Some(TkGeometryManagerSpec {"),
        "{out}"
    );
    assert!(
        out.contains("container_policy: TkGeometryContainerPolicy::Independent"),
        "{out}"
    );
    assert!(out.contains("container_option: Some(\"-inside\")"), "{out}");
    assert!(out.contains("direct_form: false"), "{out}");
    assert!(
        out.contains("placement_subcommand: Some(\"arrange\")"),
        "{out}"
    );
    assert!(
        out.contains("release_subcommands: &[\"release\", \"unmanage\"]"),
        "{out}"
    );
}

/// Every dialect the catalogue offers must have a Rust constant to
/// render, or a spec naming it produces a file that will not compile.
#[test]
fn every_catalogued_dialect_renders_to_a_constant() {
    for entry in crate::catalogue::DIALECTS.iter() {
        assert!(
            dialect_constant(entry.key).is_some(),
            "no SpecSurface constant for the catalogued dialect {}",
            entry.key
        );
    }
}

#[test]
fn a_stepped_arity_uses_the_three_argument_constructor() {
    // `stepped` is an associated function, so a builder-style chain off
    // `at_least` would not compile.
    let spec = CommandSpec {
        name: "switch",
        arity: Arity::stepped(3, Arity::UNLIMITED, 2).with_also_exact(2),
        ..CommandSpec::DEFAULT
    };
    let out = render(&draft::from_command_spec(&spec));
    assert!(
        out.contains("arity: Arity::stepped(3, Arity::UNLIMITED, 2).with_also_exact(2),"),
        "{out}"
    );
}

#[test]
fn a_multiline_summary_stays_inside_the_doc_comment() {
    // The Summary field is a textarea, so a newline with no ". " is
    // reachable; a bare continuation line would not compile.
    let mut d = draft::default_command_draft();
    d.insert("name".into(), json!("mycmd"));
    d.insert(
        "hover".into(),
        json!({
            "summary": "does a thing\nand keeps going",
            "synopsis": [],
            "snippet": "",
            "source": "",
            "examples": "",
            "return_value": "",
        }),
    );
    let out = render(&d);
    for line in out.lines().take_while(|l| !l.starts_with("use ")) {
        assert!(
            line.is_empty() || line.starts_with("//"),
            "every header line must be a comment, got: {line:?}\n{out}"
        );
    }
    assert!(
        out.contains("//! `mycmd` — does a thing\n//! and keeps going.\n"),
        "{out}"
    );
}

/// The three release keys collapse back into the one `lifecycle` field the
/// registry declares — at the command level and inside a subcommand.
///
/// Emitting the schema keys verbatim produced `introduced_version:
/// Some("21.1.0"),` inside a `SubCommand` literal, which is not a field:
/// the studio's advertised drop-in file did not compile. Found by
/// rendering `persist` back into `tcl-registry` and building it, per the
/// procedure in `tests/render_sweep.rs`.
#[test]
fn a_lifecycle_renders_as_one_field_not_three_keys() {
    const SUBS: &[SubCommand] = &[SubCommand {
        name: "add",
        lifecycle: tcl_registry::lifecycle::Lifecycle::introduced_in("21.1.0"),
        ..SubCommand::DEFAULT
    }];
    let spec = CommandSpec {
        name: "persist",
        lifecycle: tcl_registry::lifecycle::Lifecycle::introduced_in("11.0.0")
            .deprecated_from("17.0.0")
            .retired_from("21.0.0"),
        subcommands: SUBS,
        ..CommandSpec::DEFAULT
    };
    let out = render(&draft::from_command_spec(&spec));
    assert!(
        out.contains(
            "lifecycle: Lifecycle::introduced_in(\"11.0.0\")\
                 .deprecated_from(\"17.0.0\").retired_from(\"21.0.0\"),"
        ),
        "{out}"
    );
    assert!(
        out.contains("lifecycle: Lifecycle::introduced_in(\"21.1.0\"),"),
        "a subcommand's lifecycle must collapse too:\n{out}"
    );
    for key in crate::coverage::LIFECYCLE_KEYS {
        assert!(
            !out.contains(&format!("{key}:")),
            "`{key}` is a form key, not a struct field — it must never reach the spec:\n{out}"
        );
    }
}

/// A command with no lifecycle emits nothing, leaving it to `..DEFAULT`.
#[test]
fn an_unspecified_lifecycle_emits_no_field() {
    let mut d = draft::default_command_draft();
    d.insert("name".into(), json!("mycmd"));
    assert!(!render(&d).contains("lifecycle"));
}

#[test]
fn registry_owned_diagnostic_and_representation_metadata_round_trips() {
    const CONSTRAINTS: &[OptionRelation] = &[OptionRelation {
        terms: &[
            tcl_registry::OptionTerm::Option("-encoding"),
            tcl_registry::OptionTerm::Option("-nopkg"),
        ],
        ..OptionRelation::DEFAULT
    }];
    let spec = CommandSpec {
        name: "source",
        representation_effect: Some(RepresentationEffect::copy_on_write_container(0, 2)),
        option_relations: CONSTRAINTS,
        lifecycle: Lifecycle {
            introduced: None,
            deprecated: Some("8.6"),
            retired: None,
            deprecation_fix: Some(DeprecationFixHook::ReplaceMatchedWord {
                replacement: "children",
                description: "Use interp children",
                safety: DeprecationFixSafety::SemanticsEquivalent,
            }),
        },
        ..CommandSpec::DEFAULT
    };
    let out = render(&draft::from_command_spec(&spec));
    assert!(out.contains(
            "representation_effect: Some(RepresentationEffect::CopyOnWriteContainerMutation { variable_arg: 0, minimum_arguments: 2 }),"
        ));
    assert!(
        out.contains(
            "option_relations: &[OptionRelation { kind: RelationKind::MutuallyExclusive, \
                 mode: RelationMode::Assert, subject: None, \
                 terms: &[OptionTerm::Option(\"-encoding\"), \
                 OptionTerm::Option(\"-nopkg\")], surface: None, \
                 lifecycle: Lifecycle { introduced: None, deprecated: None, \
                 retired: None, deprecation_fix: None }, message: None }],"
        ),
        "{out}"
    );
    assert!(out.contains(
            "deprecation_fix: Some(DeprecationFixHook::ReplaceMatchedWord { replacement: \"children\", description: \"Use interp children\", safety: DeprecationFixSafety::SemanticsEquivalent })"
        ));
}

fn contextual_fix(_context: DeprecationFixContext<'_>) -> Option<DeprecationFixPlan> {
    None
}

#[test]
fn contextual_deprecation_hook_is_never_silently_dropped() {
    let spec = CommandSpec {
        name: "legacy",
        lifecycle: Lifecycle {
            introduced: None,
            deprecated: Some("9.0"),
            retired: None,
            deprecation_fix: Some(DeprecationFixHook::Custom {
                resolver: contextual_fix,
            }),
        },
        ..CommandSpec::DEFAULT
    };
    let draft = draft::from_command_spec(&spec);
    assert!(
        draft[crate::draft::UNRENDERABLE_KEY]
            .as_array()
            .is_some_and(|keys| keys.iter().any(|key| key == "deprecation_fix"))
    );
    let out = render(&draft);
    assert!(
        out.contains("TODO: `deprecation_fix` is set on the source command"),
        "{out}"
    );
}

#[test]
fn strings_are_escaped() {
    assert_eq!(rust_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
}

#[test]
fn suggested_path_handles_keywords_and_namespaces() {
    assert_eq!(
        suggested_path("lappend", "tcl"),
        "rust/tcl-dialect-tcl/src/lappend.rs"
    );
    assert_eq!(
        suggested_path("if", "tcl"),
        "rust/tcl-dialect-tcl/src/if_.rs"
    );
    assert_eq!(
        suggested_path("HTTP::header", "irules"),
        "rust/tcl-lib-irules/src/http__header.rs"
    );
    // A leading `::` must not leave the module name starting with `_`, and
    // a run of punctuation that is not a namespace separator collapses to
    // one.
    assert_eq!(
        suggested_path("::tcl::dict::lappend", "tcl"),
        "rust/tcl-dialect-tcl/src/tcl__dict__lappend.rs"
    );
    assert_eq!(
        suggested_path("tcl::mathop::+", "tcl"),
        "rust/tcl-dialect-tcl/src/tcl__mathop.rs"
    );
}

/// The registry files `IP::ttl` at `ip__ttl.rs` and `ip_ttl` at
/// `ip_ttl.rs`, and ships both commands in `irules`. Collapsing the `::`
/// to a single underscore put them at one path, where `pack_export` wrote
/// one file over the other and the `mod.rs` declared the module once.
#[test]
fn a_namespace_separator_is_a_double_underscore_as_the_registry_spells_it() {
    for (name, stem) in [
        ("IP::ttl", "ip__ttl"),
        ("ip_ttl", "ip_ttl"),
        ("IP::addr", "ip__addr"),
        ("ip_addr", "ip_addr"),
        ("HTTP::header", "http__header"),
        ("AAA::acct_result", "aaa__acct_result"),
        ("access2::access2_proc", "access2__access2_proc"),
    ] {
        assert_eq!(
            suggested_path(name, "irules"),
            format!("rust/tcl-lib-irules/src/{stem}.rs"),
            "{name}"
        );
    }
    assert_ne!(
        suggested_path("IP::ttl", "irules"),
        suggested_path("ip_ttl", "irules"),
    );
}

#[test]
fn the_pack_module_imports_the_spec_from_the_registry() {
    let module = render_pack_module(&[named_draft("greet")], "mylib", ModuleForm::Whole);
    assert!(
        module.contains("use tcl_registry::spec::CommandSpec;"),
        "{module}"
    );
}

#[test]
fn tcllib_surface_paths_and_module_stems_follow_the_package_convention() {
    let name = "::struct::set";
    let pack = "tcllib:struct::set";
    assert_eq!(
        suggested_path(name, pack),
        "rust/tcl-lib-struct-set/src/struct_set.rs"
    );
    let module = render_pack_module(&[named_draft(name)], pack, ModuleForm::Addition);
    assert!(
        module.contains("rust/tcl-lib-struct-set/src/lib.rs"),
        "{module}"
    );
    assert!(module.contains("mod struct_set;"), "{module}");
    assert!(module.contains("struct_set::spec(),"), "{module}");
    assert!(module.contains("the list `specs()` returns"), "{module}");
}

#[test]
fn surface_render_keeps_the_authored_hook_and_literal_text() {
    let mut draft = draft::default_command_draft();
    draft.insert("name".into(), json!("mycmd"));
    draft.insert(
        "arg_role_resolver".into(),
        json!("Some(crate::hooks::local_roles)"),
    );
    draft.insert(
        "hover".into(),
        json!({"summary": "See crate::definer::MyGrammar"}),
    );
    let out = render(&draft);
    assert!(
        out.contains("arg_role_resolver: Some(crate::hooks::local_roles),"),
        "{out}"
    );
    assert!(out.contains("crate::definer::MyGrammar"), "{out}");
}

/// A stem can now carry a `::`'s double underscore, which is exactly the
/// lint every hand-written pack suppresses.
#[test]
fn the_pack_module_allows_the_registry_module_naming() {
    let module = render_pack_module(&[named_draft("HTTP::header")], "mylib", ModuleForm::Whole);
    let allow = module.find("#![allow(non_snake_case)]").expect("the allow");
    let first_mod = module.find("\nmod ").expect("a mod line");
    assert!(allow < first_mod, "the inner attribute must lead: {module}");
    assert!(module.contains("mod http__header;"), "{module}");
}

/// A shipped pack's `mod.rs` already declares hundreds of commands, so the
/// whole-file render is a drop-in that deletes them.
#[test]
fn a_shipped_pack_renders_as_an_addition_rather_than_a_whole_file() {
    let module = render_pack_module(&[named_draft("greet")], "tcl", ModuleForm::Addition);
    assert!(module.contains("NOT A DROP-IN FILE"), "{module}");
    assert!(!module.contains("pub fn tcl_command_specs()"), "{module}");
    assert!(module.contains("mod greet;"), "{module}");
    assert!(module.contains("greet::spec(),"), "{module}");
    assert!(module.contains("tcl_command_specs()"), "{module}");
}

/// A `speclib` name is free text, and the directory is seeded from it, so
/// `my-lib` must not reach the output as `my-lib_command_specs`.
#[test]
fn the_collector_is_an_identifier_whatever_the_directory_is_called() {
    let module = render_pack_module(&[named_draft("greet")], "my-lib", ModuleForm::Whole);
    assert!(module.contains("pub fn my_lib_command_specs()"), "{module}");
}

#[test]
fn an_enum_edited_as_an_expression_keeps_its_type_path() {
    let spec = CommandSpec {
        name: "lappend",
        var_elements_effect: Some(tcl_registry::types::VarElementsEffect::SetsDictValue),
        ..CommandSpec::DEFAULT
    };
    let out = render(&draft::from_command_spec(&spec));
    assert!(
        out.contains("var_elements_effect: Some(VarElementsEffect::SetsDictValue),"),
        "the field is an Option, so the expression carries its own Some:\n{out}"
    );
}
