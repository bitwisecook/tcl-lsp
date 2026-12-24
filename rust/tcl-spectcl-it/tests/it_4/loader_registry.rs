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

//! The `.tclspec` loader against the live registry: availability rows resolve
//! against the shipped surfaces, native hook ids name shipped callbacks, a
//! reference body derives the command's implementation, and the static fast path
//! and the interpreter load a pack to the same registry rows.

use std::path::PathBuf;

use tcl_registry::arg_role::ArgRole;
use tcl_registry::pack_hooks::{HookFamily, HookInput, HookInputs};
use tcl_registry::value_transfer::{DeclaredEvaluation, DeclaredSemantics, SemanticsDeclaration};
use tcl_spectcl::catalogue;
use tcl_spectcl::discovery::{Origin, PackFile, Tier};
use tcl_spectcl::loader::{EvalOptions, HookOwner, HookSource, evaluate_pack, evaluate_pack_with};
use tcl_spectcl::pack::{PackSet, Severity, load_in_memory};

/// What a notice of this pass says first.
const ASKED: &str = "`-evaluate` asks for the reference body";

fn context_for(environment: &str) -> &'static tcl_registry::model::ResolvedContext {
    tcl_registry::model::ingress::static_document_context_for(environment)
}

#[test]
fn actual_availability_query_refuses_unknown_requirement_and_unknown_declared_support() {
    crate::install_surfaces();
    crate::install_surfaces();
    for source in [
        "speclib probe 2.0 {if {[available? {klingon}]} {command bad {arity 1}}}",
        "speclib probe 2.0 {default available {klingon}; if {[available? {tcl 8.6-}]} {command bad {arity 1}}}",
    ] {
        let pack = evaluate_pack(source);
        assert!(pack.command("bad").is_none());
        assert!(
            pack.notices
                .iter()
                .any(|notice| notice.message.contains("no boolean answer")),
            "{:?}",
            pack.notices
        );
    }
}

#[test]
fn genuine_templated_single_word_body_keeps_the_authored_registration() {
    crate::install_surfaces();
    crate::install_surfaces();
    for source in [
        "speclib demo 1.1 {set body unsafe_command; command one $body}",
        "speclib demo 1.1 {proc define {name body} {command $name $body}; define one unsafe_command}",
    ] {
        let pack = evaluate_pack(source);
        let spec = pack
            .command("one")
            .expect("actual evaluated body is not identified by whitespace");
        // `pure` is a subcommand row; a one-word command body uses a command row.
        assert!(spec.spec.unsafe_command, "{:?}", pack.notices);
    }
}

#[test]
fn original_loader_notice_geometry_refuses_helper_and_changed_evaluated_parent_bodies() {
    crate::install_surfaces();
    crate::install_surfaces();
    // Genuine evaluated captures disagree with an existing same-line source
    // declaration. The established reader may keep its verbatim text, but
    // neither that preference nor a later row match may restore ownership.
    for source in [
        "speclib demo 1 {proc emit {} {command demo {arty 9}}; emit; command demo {arty 1}}",
        "speclib demo 1 {set body {arty 9}; command demo $body; command demo {arty 1}}",
    ] {
        let pack = evaluate_pack(source);
        let notices: Vec<_> = pack
            .notices
            .iter()
            .filter(|notice| notice.message.contains("unknown property `arty`"))
            .collect();
        assert!(
            !notices.is_empty(),
            "the real loader must still report: {:?}",
            pack.notices
        );
        assert!(
            notices.iter().all(|notice| notice.subject.is_none()),
            "a changed/helper parent cannot donate original source geometry: {:?}",
            pack.notices
        );
    }
}

/// A pack whose command is backed by `body`, evaluable by its author's word.
fn load(rows: &str, body: &str) -> PackSet {
    load_asserting(rows, body, true)
}

fn load_asserting(rows: &str, body: &str, evaluate: bool) -> PackSet {
    let flag = if evaluate { " -evaluate" } else { "" };
    let source = format!(
        "speclib vendor 2.0 {{\n    command vendor::f {{\n        {rows}\n        \
         runtime_backing tcl-body {{-pack-text {{{body}}}{flag}}}\n    }}\n}}\n"
    );
    load_in_memory(vec![(
        PackFile {
            tier: Tier::Workspace,
            path: PathBuf::from("vendor.tclspec"),
            origin: Origin::Setting,
            dependency_tier: None,
        },
        source,
    )])
}

fn says(set: &PackSet, needle: &str) -> bool {
    set.notices
        .iter()
        .any(|notice| notice.severity == Severity::Warning && notice.message.contains(needle))
}

fn says_nothing_of_it(set: &PackSet) -> bool {
    !set.notices
        .iter()
        .any(|notice| notice.message.contains(ASKED))
}

/// The derivation is the author's to ask for: the same bodies, with the same
/// rows, derive nothing and draw nothing when the backing does not say
/// `-evaluate`.
#[test]
fn a_body_nobody_asked_to_have_evaluated_derives_nothing_and_says_nothing() {
    crate::install_surfaces();
    crate::install_surfaces();
    for body in [
        "proc vendor::f {x} {expr {$x * 2}}",
        "proc vendor::f {x} {upvar 1 $x y; set y}",
        "return 1",
    ] {
        let set = load_asserting("arity 1", body, false);
        let command = &set.packs[0].commands[0];
        assert!(
            matches!(command.spec.semantics, SemanticsDeclaration::Inherited),
            "{body}"
        );
        assert!(command.hooks.is_empty(), "{body}: {:?}", command.hooks);
        assert!(says_nothing_of_it(&set), "{body}: {:?}", set.notices);
        assert!(!command.spec.runtime_backing.evaluates());
    }
    let asked = load("arity 1", "proc vendor::f {x} {expr {$x * 2}}");
    assert!(asked.packs[0].commands[0].spec.runtime_backing.evaluates());
}

#[test]
fn a_body_the_sandbox_cannot_run_is_a_warning_on_the_commands_row_and_derives_nothing() {
    crate::install_surfaces();
    crate::install_surfaces();
    for (body, reason) in [
        ("proc vendor::f {x} {upvar 1 $x y; set y}", "`upvar`"),
        ("proc vendor::f {x} {clock seconds}", "`clock`"),
        ("proc vendor::f {x} {expr {rand()}}", "`rand`"),
        ("proc vendor::f {x} {set ::g $x}", "variable"),
        (
            "proc vendor::f {x} {if {$x} {return 1}; return 2}",
            "`return`",
        ),
        ("proc vendor::f {x {y 1}} {set x}", "parameter `y`"),
    ] {
        let set = load("arity 1", body);
        let command = &set.packs[0].commands[0];
        assert!(
            matches!(command.spec.semantics, SemanticsDeclaration::Inherited),
            "{body}"
        );
        assert!(command.hooks.is_empty(), "{body}: {:?}", command.hooks);
        assert!(says(&set, reason), "{body}: {:?}", set.notices);
        let row = set
            .notices
            .iter()
            .find(|notice| notice.message.contains(ASKED))
            .expect("said");
        assert_eq!(row.context, "command vendor::f");
        assert_eq!(row.line, command.line);
        assert_eq!(row.severity, Severity::Warning, "the author asked");
    }
}

#[test]
fn a_body_the_sandbox_runs_is_the_commands_declared_implementation() {
    crate::install_surfaces();
    crate::install_surfaces();
    let set = load("arity 2", "proc vendor::f {a b} {string cat $a $b}");
    let command = &set.packs[0].commands[0];
    let SemanticsDeclaration::Declared(declared) = command.spec.semantics else {
        panic!("derived: {:?}", command.spec.semantics);
    };
    let declared = declared.as_declared().expect("a declared implementation");
    let DeclaredEvaluation::Implementation(implementation) = declared.evaluation else {
        panic!("an implementation");
    };
    assert_eq!(implementation.slot, None, "the host plan binds the slot");
    assert_eq!(implementation.capability.inputs.len(), 2);
    let [hook] = &command.hooks[..] else {
        panic!("one hook: {:?}", command.hooks);
    };
    assert_eq!(
        (hook.owner.clone(), hook.field),
        (HookOwner::Command, "evaluate")
    );
    assert_eq!(hook.family, HookFamily::Evaluate);
    assert_eq!(hook.line, command.line);
    let HookSource::Body { params, inputs, .. } = &hook.source else {
        panic!("a Tcl body: {:?}", hook.source);
    };
    assert_eq!(params, &["a".to_owned(), "b".to_owned()]);
    assert_eq!(inputs, &HookInputs::declared([HookInput::Words]));
    assert!(says_nothing_of_it(&set), "{:?}", set.notices);
}

#[test]
fn a_command_with_subcommands_is_not_derived() {
    crate::install_surfaces();
    crate::install_surfaces();
    let set = load(
        "arity 1..\n        subcommand get {\n            arity 1\n        }",
        "proc vendor::f {x} {expr {$x * 2}}",
    );
    let command = &set.packs[0].commands[0];
    assert_eq!(command.hooks, [] as [tcl_spectcl::loader::HookDecl; 0]);
    assert!(says(&set, "subcommands or forms"), "{:?}", set.notices);
}

#[test]
fn an_asserted_text_that_is_not_one_proc_says_so() {
    crate::install_surfaces();
    crate::install_surfaces();
    for body in [
        "return 1",
        "proc other::g {x} {set x}",
        "set x 1\nproc vendor::f {x} {set x}",
    ] {
        let set = load("arity 1", body);
        assert!(
            says(&set, "not exactly one `proc`"),
            "{body}: {:?}",
            set.notices
        );
        assert_eq!(
            set.packs[0].commands[0].hooks,
            [] as [tcl_spectcl::loader::HookDecl; 0]
        );
    }
}

#[test]
fn the_declared_arity_must_be_the_bodys_parameters() {
    crate::install_surfaces();
    crate::install_surfaces();
    for rows in [
        "arity 1..2",
        "arity 0..",
        "arity 2",
        "arity 1\n        arity 1..2 -introduced 2.0",
    ] {
        let set = load(rows, "proc vendor::f {x} {expr {$x * 2}}");
        let command = &set.packs[0].commands[0];
        assert!(
            matches!(command.spec.semantics, SemanticsDeclaration::Inherited),
            "{rows}: derived against another arity"
        );
        assert!(says(&set, "another arity"), "{rows}: {:?}", set.notices);
    }
    let set = load("arity 1", "proc vendor::f {x} {expr {$x * 2}}");
    assert!(matches!(
        set.packs[0].commands[0].spec.semantics,
        SemanticsDeclaration::Declared(_)
    ));
}

#[test]
fn what_the_author_states_about_evaluation_is_left_as_written_and_the_assertion_is_a_contradiction()
{
    crate::install_surfaces();
    let body = "proc vendor::f {x} {expr {$x * 2}}";

    // `semantics none` abstains, and stays that way.
    let none = load("arity 1\n        semantics none", body);
    let command = &none.packs[0].commands[0];
    assert!(matches!(
        command.spec.semantics,
        SemanticsDeclaration::Declined
    ));
    assert!(command.hooks.is_empty(), "{:?}", command.hooks);

    // A `semantics` row without a route stays without one: nothing runs.
    let rows = load(
        "arity 1\n        semantics {effects {no_store_writes}}",
        body,
    );
    let command = &rows.packs[0].commands[0];
    let SemanticsDeclaration::Declared(declared) = command.spec.semantics else {
        panic!("the author's declaration: {:?}", command.spec.semantics);
    };
    let declared = declared.as_declared().expect("a declared semantics");
    assert!(
        declared.implementation().is_none(),
        "no implementation the author did not write: {declared:?}"
    );
    assert!(command.hooks.is_empty(), "{:?}", command.hooks);

    // An `evaluate` statement is the command's implementation, with its own body.
    let written = load(
        "arity 1\n        evaluate -implementation vendor.f.v1 -host bounded_tcl {\n            \
         inputs {arg 0 exact}\n            body {x} {fold [string cat mine $x]}\n        }",
        body,
    );
    let command = &written.packs[0].commands[0];
    let SemanticsDeclaration::Declared(declared) = command.spec.semantics else {
        panic!("the author's declaration: {:?}", command.spec.semantics);
    };
    let implementation = declared
        .as_declared()
        .and_then(DeclaredSemantics::implementation)
        .expect("the author's implementation");
    assert_eq!(implementation.capability.identity.id, "vendor.f.v1");
    let [hook] = &command.hooks[..] else {
        panic!("the author's one body: {:?}", command.hooks);
    };
    let HookSource::Body { body, .. } = &hook.source else {
        panic!("a body");
    };
    assert!(body.contains("mine"), "{body}");

    for set in [&none, &rows, &written] {
        assert!(says(set, "states its own evaluation"), "{:?}", set.notices);
    }
}

#[test]
fn a_short_native_id_is_a_load_notice() {
    crate::install_surfaces();
    crate::install_surfaces();
    let pack = evaluate_pack(
        "speclib probe 2.2 {\n\
         command demo {\n\
         \x20   arity 1\n\
         \x20   evaluate -native evaluate\n\
         \x20   evaluate -direct nonexistent\n\
         \x20   semantics -native demo::semantics\n\
         \x20   facts -native facts\n\
         \x20   subcommand go {\n\
         \x20       evaluate -native go::evaluate\n\
         \x20   }\n\
         }\n\
         }",
    );
    let messages: Vec<&str> = pack
        .notices
        .iter()
        .map(|notice| notice.message.as_str())
        .collect();
    for expected in [
        "`evaluate -native evaluate` is not this scope's id; spell it `demo::evaluate`",
        "unknown direct evaluator `nonexistent` dropped",
        "`semantics -native demo::semantics` names nothing this build ships",
        "`facts -native facts` is not this scope's id; spell it `demo::facts`",
        "`evaluate -native go::evaluate` is not this scope's id; spell it `demo::go::evaluate`",
    ] {
        assert!(
            messages.iter().any(|message| message.contains(expected)),
            "{expected}: {messages:#?}"
        );
    }
    let demo = pack.command("demo").unwrap().spec;
    assert!(matches!(demo.semantics, SemanticsDeclaration::Inherited));
    assert!(matches!(
        demo.subcommands[0].semantics,
        SemanticsDeclaration::Inherited
    ));
}

/// A package-only `available` row gates, it does not narrow.
///
/// `available {package Foo}` is 2.0's spelling of 1.x's bare
/// `required_package Foo`, which never said *where* a command lives. If
/// the row counted towards the surface it would leave an empty
/// disjunction — a command available nowhere, with nothing logged — so
/// the surface stays open and the requirement alone gates it.
#[test]
fn a_package_only_available_row_leaves_the_surface_open() {
    crate::install_surfaces();
    crate::install_surfaces();
    let pack = evaluate_pack(
        "speclib probe 2.0 {\n ambient_package Foo 1.0\n \
             command demo {\n arity 0\n available {package Foo}\n }\n}",
    );
    assert!(pack.notices.is_empty(), "{:?}", pack.notices);
    let spec = pack.command("demo").expect("demo loads").spec;
    assert_eq!(spec.surface, None, "the row states no provider surface");
    assert_eq!(spec.required_package, Some("Foo"));

    let context = tcl_registry::model::ingress::static_document_context_for("tcl9.0");
    assert!(
        context.spec_available(spec),
        "an open world admits a command gated on an installable package"
    );

    // A core row alongside it still narrows, and the package still gates.
    let pack = evaluate_pack(
        "speclib probe 2.0 {\n command demo {\n arity 0\n \
             available {tcl 8.6-} {package Foo}\n }\n}",
    );
    let spec = pack.command("demo").expect("demo loads").spec;
    assert!(spec.surface.is_some(), "the core row is the surface");
    assert_eq!(spec.required_package, Some("Foo"));
    assert!(
        !context_for("tcl8.4").spec_available(spec),
        "8.4 is below the declared floor"
    );
}

#[test]
fn source_configuration_reference_has_static_and_evaluated_loader_parity() {
    crate::install_surfaces();
    crate::install_surfaces();
    let source = "speclib probe 2.0 { command sample { subcommand compare { \
                      source_configuration_reference DataGroupComparison } } }";
    let fast = evaluate_pack(source);
    let evaluated = evaluate_pack_with(
        source,
        &EvalOptions {
            static_fast_path: false,
            ..EvalOptions::default()
        },
    );
    let templated = evaluate_pack(
        "speclib probe 2.0 { set layout DataGroupComparison; \
             command sample { subcommand compare { \
               source_configuration_reference $layout } } }",
    );
    for pack in [&fast, &evaluated, &templated] {
        assert!(pack.load_error.is_none(), "{:?}", pack.load_error);
        assert!(pack.notices.is_empty(), "{:?}", pack.notices);
        assert_eq!(
            pack.command("sample").unwrap().spec.subcommands[0].source_configuration_reference,
            Some(tcl_registry::SourceConfigurationReferenceLayout::DataGroupComparison)
        );
    }
    assert_eq!(
        format!("{:?}", fast.command("sample").unwrap().spec),
        format!("{:?}", evaluated.command("sample").unwrap().spec)
    );
    assert_eq!(
        format!("{:?}", fast.command("sample").unwrap().spec),
        format!("{:?}", templated.command("sample").unwrap().spec)
    );
}

#[test]
fn native_cardinality_role_contract_loads_and_tcl_count_hook_is_rejected() {
    crate::install_surfaces();
    crate::install_surfaces();
    let pack = evaluate_pack(
        r"speclib counts 1.0 {
            command copied {
                arg_role_count_resolver -native foreach::arg_role_count_resolver
                arg_role_resolver_roles Body
            }
            command unsupported {
                arg_role_count_resolver {nwords} {return {2 Body}}
                arg_role_resolver_roles Body
            }
        }",
    );
    let selected = pack.command("copied").expect("native contract loads");
    let resolver = selected
        .spec
        .arg_role_count_resolver
        .expect("actual count resolver");
    assert_eq!(resolver(3), vec![(2, ArgRole::Body)]);
    assert_eq!(resolver(5), vec![(4, ArgRole::Body)]);
    assert!(pack.command("unsupported").is_none());
    assert!(
        pack.notices
            .iter()
            .any(|notice| notice.message.contains("Tcl count hooks are unsupported"))
    );
}

#[test]
fn native_scan_count_contracts_load_without_value_hooks() {
    crate::install_surfaces();
    crate::install_surfaces();
    let pack = evaluate_pack(
        r"speclib scans 1.0 {
                command copiedscan {
                    arg_role_count_resolver -native scan::arg_role_count_resolver
                    arg_role_resolver_roles {ScanFormat VarWrite}
                }
                command copiedbinary {
                    arg_role_count_resolver -native binary::scan::arg_role_count_resolver
                    arg_role_resolver_roles {ScanFormat VarWrite}
                }
            }",
    );
    for name in ["copiedscan", "copiedbinary"] {
        let spec = &pack
            .command(name)
            .expect("native cardinality descriptor")
            .spec;
        assert!(spec.arg_role_resolver.is_none());
        assert_eq!(
            spec.arg_role_count_resolver
                .expect("count-only native hook")(4),
            vec![
                (1, ArgRole::ScanFormat),
                (2, ArgRole::VarWrite),
                (3, ArgRole::VarWrite)
            ]
        );
    }
}

#[test]
fn native_structured_layout_loads_and_conflicting_inputs_are_rejected() {
    crate::install_surfaces();
    crate::install_surfaces();
    let pack = evaluate_pack(
        r"speclib layouts 1.0 {
            command copied {
                arg_role_layout_resolver -native regsub::arg_role_layout_resolver
                arg_role_resolver_roles {Pattern FormatString VarWrite}
            }
            command unsupported {
                arg_role_layout_resolver {words options} {return {0 Pattern}}
                arg_role_resolver_roles Pattern
            }
            command conflict {
                arg_role_layout_resolver -native regsub::arg_role_layout_resolver
                arg_role_count_resolver -native foreach::arg_role_count_resolver
                arg_role_resolver_roles {Pattern FormatString VarWrite Body}
            }
        }",
    );
    assert!(
        pack.command("copied")
            .unwrap()
            .spec
            .arg_role_layout_resolver
            .is_some()
    );
    assert!(pack.command("unsupported").is_none());
    assert!(pack.command("conflict").is_none());
    assert!(
        pack.notices
            .iter()
            .any(|notice| notice.message.contains("Tcl layout hooks are unsupported"))
    );
    assert!(
        pack.notices
            .iter()
            .any(|notice| notice.message.contains("mutually exclusive"))
    );
}

/// Native folder IDs select their actual command/subcommand callbacks.
/// Unknown or mismatched IDs retain a notice and abstaining placeholder.
#[test]
fn a_native_fold_id_installs_the_shipped_folder() {
    crate::install_surfaces();
    crate::install_surfaces();
    let pack = evaluate_pack(
        "speclib probe 2.2 {\n\
             command string {\n\
                 subcommand range {\n\
                     arity 3\n\
                     const_fold -native string::range::const_fold\n\
                 }\n\
                 subcommand is {\n\
                     arity 2..\n\
                     const_fold_versioned -native string::is::const_fold_versioned\n\
                 }\n\
             }\n\
             command probe::short {\n\
                 arity 3\n\
                 const_fold -native string::range\n\
             }\n\
             command probe::unknown {\n\
                 arity 1\n\
                 const_fold -native probe::unknown::const_fold\n\
             }\n\
             }",
    );
    let string = pack.command("string").expect("declared");
    let sub = |name: &str| {
        string
            .spec
            .subcommands
            .iter()
            .find(|sub| sub.name == name)
            .expect("declared")
    };
    let range = sub("range").const_fold.expect("a folder");
    assert_eq!(range(&["abcdef", "1", "3"]).as_deref(), Some("bcd"));
    let is = sub("is").const_fold_versioned.expect("a folder");
    assert_eq!(
        is(&["integer", "42"], Some(tcl_dialect::TclVersion::V9_0)).as_deref(),
        Some("1")
    );
    for name in ["probe::short", "probe::unknown"] {
        let fold = pack
            .command(name)
            .expect("declared")
            .spec
            .const_fold
            .expect("the placeholder");
        assert_eq!(fold(&["abcdef", "1", "3"]), None, "{name}");
    }
    let notices: Vec<&str> = pack
        .notices
        .iter()
        .map(|notice| notice.message.as_str())
        .collect();
    assert!(
        notices.iter().any(|notice| notice.contains(
            "`const_fold -native string::range` is not this scope's id; spell it \
                 `probe::short::const_fold`"
        )),
        "{notices:#?}"
    );
    assert!(
        notices.iter().any(|notice| notice.contains(
            "`const_fold -native probe::unknown::const_fold` names nothing this build ships"
        )),
        "{notices:#?}"
    );
    assert_eq!(notices.len(), 2, "{notices:#?}");
}

/// Every hook family's `-native ID` installs the shipped function its scope
/// names, and says so when it names none (#2130).
#[test]
fn a_native_hook_id_is_checked_in_every_family_and_scope() {
    crate::install_surfaces();
    let pack = evaluate_pack(
        "speclib probe 2.2 {\n\
         command probe::cmd {\n\
             arity 1\n\
             script_timing_resolver -native send\n\
             context_gate -native probe::cmd::context_gate\n\
             option -x -takes value -arity-hook -native probe::cmd::x::arity\n\
         }\n\
         command probe::sub {\n\
             subcommand one {\n\
                 arity 1\n\
                 literal_argument_validator -native trace::add::literal_argument_validator\n\
                 command_prefix_resolver -native probe::sub::one::command_prefix_resolver\n\
                 option -y -takes value \
                     -arity-hook -native probe::sub::one::-y::options.arity_hook\n\
             }\n\
         }\n\
         command send {\n\
             arity 1..\n\
             script_timing_resolver -native send::script_timing_resolver\n\
         }\n\
         command return {\n\
             arity 0..\n\
             option -errorstack -takes list \
                 -arity-hook -native return::-errorstack::options.arity_hook\n\
         }\n\
         }",
    );
    let notices: Vec<&str> = pack
        .notices
        .iter()
        .map(|notice| notice.message.as_str())
        .collect();
    for expected in [
        "`script_timing_resolver -native send` is not this scope's id; spell it \
         `probe::cmd::script_timing_resolver`",
        "`context_gate -native probe::cmd::context_gate` names nothing this build ships",
        "`options.arity_hook -native probe::cmd::x::arity` is not this scope's id; spell it \
         `probe::cmd::-x::options.arity_hook`",
        "`literal_argument_validator -native trace::add::literal_argument_validator` is not \
         this scope's id; spell it `probe::sub::one::literal_argument_validator`",
        "`command_prefix_resolver -native probe::sub::one::command_prefix_resolver` names \
         nothing this build ships",
        "`options.arity_hook -native probe::sub::one::-y::options.arity_hook` names nothing \
         this build ships",
    ] {
        assert!(
            notices.iter().any(|notice| notice.contains(expected)),
            "{expected}: {notices:#?}"
        );
    }
    assert_eq!(notices.len(), 6, "{notices:#?}");

    let shipped = |name: &str| {
        tcl_registry::model::resolve_environment("tk")
            .default_context_registry()
            .commands()
            .specs(name)
            .iter()
            .find_map(|spec| spec.script_timing_resolver)
            .expect("a shipped resolver")
    };
    let loaded = &pack.command("send").expect("declared").spec;
    assert!(std::ptr::fn_addr_eq(
        loaded.script_timing_resolver.expect("installed"),
        shipped("send")
    ));
}

/// Every `HookFamily` variant and the `semantics` / `evaluate` / `facts`
/// fields own a `SCOPE::FIELD`-keyed family in the installed surfaces' hook
/// tables (`docs/design/compiler/value-evaluation.md` § *`-native ID`, and
/// the per-family catalogues*). Each studio picker lists exactly the ids the
/// installed tables register, in install order; each id resolves through the
/// lookup the loader uses; and each carries a picker label, so a table that
/// gains a shipped entry without a label fails here.
#[test]
fn native_hook_catalogues_are_the_installed_registrations() {
    fn check<T: Copy>(
        what: &str,
        family: tcl_registry::HookFamilyRows<T>,
        catalogue: &[catalogue::Variant],
    ) {
        let installed = tcl_registry::installed();
        let keys: Vec<&str> = catalogue.iter().map(|variant| variant.key).collect();
        assert_eq!(
            keys,
            installed.native_hook_ids(family),
            "the {what} picker is out of step with the hook tables"
        );
        for variant in catalogue {
            assert!(
                installed.native_hook(variant.key, family).is_some(),
                "{what}: {} does not resolve",
                variant.key
            );
            assert_ne!(
                variant.doc, variant.key,
                "{what}: {} has no picker label",
                variant.key
            );
        }
    }
    crate::install_surfaces();
    crate::install_surfaces();
    check(
        "arg_role_resolver",
        |table| table.arg_role_resolver,
        catalogue::arg_role_resolver_native(),
    );
    check(
        "command_prefix_resolver",
        |table| table.command_prefix_resolver,
        catalogue::command_prefix_resolver_native(),
    );
    check(
        "script_timing_resolver",
        |table| table.script_timing_resolver,
        catalogue::script_timing_resolver_native(),
    );
    check(
        "const_fold",
        |table| table.const_fold,
        catalogue::const_fold_native(),
    );
    check(
        "const_fold_versioned",
        |table| table.const_fold_versioned,
        catalogue::const_fold_versioned_native(),
    );
    check(
        "taint_sink_gate",
        |table| table.taint_sink_gate,
        catalogue::taint_sink_gate_native(),
    );
    check(
        "context_gate",
        |table| table.context_gate,
        catalogue::context_gate_native(),
    );
    check(
        "literal_argument_validator",
        |table| table.literal_argument_validator,
        catalogue::literal_argument_validator_native(),
    );
    check(
        "clause_shape_check",
        |table| table.clause_shape_check,
        catalogue::clause_shape_check_native(),
    );
    check(
        "option_arity",
        |table| table.option_arity,
        catalogue::option_arity_native(),
    );
    check(
        "constraints",
        |table| table.constraints,
        catalogue::constraints_native(),
    );
    check(
        "state_transition_resolver",
        |table| table.state_transition_resolver,
        catalogue::state_transition_resolver_native(),
    );
    check(
        "semantics",
        |table| table.semantics,
        catalogue::semantics_native(),
    );
    check(
        "evaluate",
        |table| table.evaluate,
        catalogue::evaluate_native(),
    );
    check("facts", |table| table.facts, catalogue::facts_native());
}

/// `definition_body NAME` resolves through the installed surfaces' hook
/// tables, not a list in the loader: each name a pack may write is the grammar
/// a shipped definer command uses, and the names are the seven the shipped
/// surfaces register, in install order.
#[test]
fn named_definition_bodies_are_the_installed_definers_grammars() {
    crate::install_surfaces();
    let registered = tcl_spectcl::shipped_definition_bodies();
    let names: Vec<&str> = registered.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        [
            "tcloo",
            "tcloo-abstract",
            "tcloo-configurable",
            "snit",
            "snit-widget",
            "clay",
            "itcl"
        ]
    );
    let used: Vec<&tcl_registry::definer::DefinitionBodyGrammar> = tcl_registry::installed()
        .surfaces()
        .iter()
        .flat_map(|surface| surface.specs())
        .filter_map(|spec| spec.definition_body)
        .collect();
    for (name, grammar) in registered {
        assert!(
            used.iter().any(|shipped| std::ptr::eq(*shipped, grammar)),
            "`definition_body {name}` names no installed command's grammar"
        );
    }
}

/// A brace continuation in a body folds the way the interpreter folds it, so
/// the static fast path and the interpreter load the same pack, and a command
/// named by a variable is loaded by the interpreter.
#[test]
fn static_speclib_body_folds_brace_continuations_like_interpreter() {
    crate::install_surfaces();
    let source = "speclib demo 2.0 {command demo {hover -summary {before\\\n  after}; arity 1}}";
    let static_pack = evaluate_pack(source);
    let interpreter_pack = evaluate_pack_with(
        source,
        &EvalOptions {
            static_fast_path: false,
            ..EvalOptions::default()
        },
    );
    assert_eq!(
        tcl_spectcl::golden::render(&static_pack),
        tcl_spectcl::golden::render(&interpreter_pack)
    );
    assert_eq!(
        static_pack.commands[0].line,
        interpreter_pack.commands[0].line
    );
    let computed = evaluate_pack("speclib demo 2.0 {set name demo; command $name {arity 1}}");
    assert!(
        computed.command("demo").is_some(),
        "the interpreter loads a computed command name: {:?}",
        computed.notices
    );
}

#[test]
fn original_abstract_definition_grammar_loads_without_changing_factory_visibility() {
    crate::install_surfaces();
    // naming.tcloo.original-abstract-manufacturer-public-visibility
    // docs/design/analysis/name-resolution-proofs/tcloo-original-abstract-manufacturer-public-visibility.md
    let pack = evaluate_pack(
        "speclib probe 1.1 { command makeAbstract { definition_body tcloo-abstract; \
             manufacturer create -names-instance-at 1 -definition-body-at 2 -constructor-args-from 2 } }",
    );
    assert!(pack.notices.is_empty(), "{:?}", pack.notices);
    let spec = &pack.command("makeAbstract").unwrap().spec;
    let grammar = spec.definition_body.unwrap();
    for selector in ["create", "new", "createWithNamespace"] {
        assert_eq!(
            grammar.manufacturer(selector).unwrap().visibility,
            tcl_registry::definer::MemberVisibility::Unexported
        );
    }
    assert_eq!(
        spec.manufacturer_methods[0].visibility,
        tcl_registry::definer::MemberVisibility::Exported
    );
    assert!(spec.native_result.is_none());
}
