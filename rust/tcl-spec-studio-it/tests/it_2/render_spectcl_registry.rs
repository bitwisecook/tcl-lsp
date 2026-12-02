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

//! The pack renderer against the live registry: what a shipped command renders
//! to reloads to the same descriptors, and the header's vocabulary agrees with
//! the body's spelling.

use serde_json::{Value, json};
use tcl_spec_studio::draft::{self, Draft};
use tcl_spec_studio::render_spectcl::{
    DSL_VERSION, render_pack, render_pack_reporting, render_pack_with_version,
};
use tcl_spec_studio::spectcl;

fn str_of(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn as_array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn drafted(name: &str) -> Draft {
    let mut d = draft::default_command_draft();
    d.insert("name".into(), json!(name));
    d
}

#[test]
#[allow(clippy::too_many_lines)]
fn authored_source_configuration_reference_survives_render_load_and_draft() {
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    use tcl_registry::{
        AuthoredSourceConfigurationReference, CommandRegistry, CommandSpec,
        ConfigurationObjectFamily, InvocationWord, InvocationWords,
        SourceConfigurationReferenceLayout, SubCommand,
    };
    static OPTIONS: &[tcl_registry::hover::OptionSpec] = &[tcl_registry::hover::OptionSpec {
        name: "--",
        ..tcl_registry::hover::OptionSpec::DEFAULT
    }];
    static MEMBERS: &[SubCommand] = &[
        SubCommand {
            name: "compare",
            options: OPTIONS,
            source_configuration_reference: Some(
                SourceConfigurationReferenceLayout::DataGroupComparison,
            ),
            ..SubCommand::DEFAULT
        },
        SubCommand {
            name: "plain",
            ..SubCommand::DEFAULT
        },
    ];
    crate::install_surfaces();
    let spec = CommandSpec {
        name: "probe::references",
        subcommands: MEMBERS,
        ..CommandSpec::DEFAULT
    };
    let before = draft::from_command_spec(&spec);
    assert!(tcl_spec_studio::schema::command_field("source_configuration_reference").is_none());
    assert!(before["subcommands"][1]["source_configuration_reference"].is_null());
    let text = render_pack(std::slice::from_ref(&before), "probe");
    assert!(
        text.contains("source_configuration_reference DataGroupComparison"),
        "{text}"
    );
    let rust = tcl_spec_studio::render_rs::render(&before);
    assert!(
        rust.contains("Some(SourceConfigurationReferenceLayout::DataGroupComparison)"),
        "{rust}"
    );
    let pack = spectcl::evaluate_pack(&text);
    assert!(pack.notices.is_empty(), "{:?}\n{text}", pack.notices);
    let reloaded = pack.command("probe::references").unwrap().spec;
    assert_eq!(draft::from_command_spec(reloaded), before, "{text}");

    let mut original_registry = CommandRegistry::build_default();
    original_registry.insert(spec);
    let mut reloaded_registry = CommandRegistry::build_default();
    reloaded_registry.insert(reloaded.clone());
    let project = |registry: &CommandRegistry, args: &[InvocationWord<'_>]| {
        registry
            .resolve_structured_invocation(
                InvocationWords::structured(Literal("probe::references"), args),
                None,
            )
            .resolved()
            .unwrap()
            .authored_source_configuration_reference_operand()
    };
    for (args, argument, selection_unknown) in [
        (
            vec![
                Literal("compare"),
                Dynamic,
                Literal("equals"),
                Literal("dg"),
            ],
            3,
            true,
        ),
        (
            vec![
                Literal("compare"),
                Literal("--"),
                Dynamic,
                Literal("equals"),
                Literal("dg"),
            ],
            4,
            false,
        ),
    ] {
        let expected = Some(AuthoredSourceConfigurationReference {
            argument,
            comparison_item: Some(argument - 2),
            family: ConfigurationObjectFamily::DataGroup,
            selection_unknown,
        });
        assert_eq!(project(&original_registry, &args), expected);
        assert_eq!(project(&reloaded_registry, &args), expected);
    }
    for args in [
        [Literal("plain"), Dynamic, Literal("equals"), Literal("dg")],
        [
            Literal("compare"),
            Dynamic,
            Literal("unknown"),
            Literal("dg"),
        ],
    ] {
        assert_eq!(project(&original_registry, &args), None);
        assert_eq!(project(&reloaded_registry, &args), None);
    }
    let invalid = text.replace(
        "source_configuration_reference DataGroupComparison",
        "source_configuration_reference Unknown",
    );
    let invalid_pack = spectcl::evaluate_pack(&invalid);
    assert_ne!(invalid_pack.notices, [] as [tcl_spectcl::Notice; 0]);
    assert!(
        invalid_pack
            .command("probe::references")
            .unwrap()
            .spec
            .subcommands[0]
            .source_configuration_reference
            .is_none()
    );
}

#[test]
fn availability_rows_reload_to_the_set_they_were_written_from() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let seeded = draft::from_command_spec(registry.get("lsort").expect("the lsort spec"));
    let text = render_pack(std::slice::from_ref(&seeded), "probe");
    // `{all-tcl f5-irules}` in the algebra, and `-nocase`'s 8.5+ gate.
    assert!(text.contains("available {tcl 8.4-} {f5-irules}"), "{text}");
    assert!(text.contains("-available {tcl 8.5-}"), "{text}");
    // …and not a legacy row anywhere: the prose may say the word
    // "dialects", so the check is on the row spellings themselves.
    assert!(!text.contains("dialects {all-tcl f5-irules}"), "{text}");
    assert!(!text.contains("-dialects tcl8.5+"), "{text}");

    let pack = spectcl::evaluate_pack(&text);
    let spec = pack.commands.first().expect("the command").spec;
    let reloaded = draft::from_command_spec(spec);
    assert_eq!(reloaded["surface"], seeded["surface"]);
    let gate = |draft: &Draft, option: &str| -> Value {
        as_array(&draft["options"])
            .iter()
            .find(|o| str_of(&o["name"]) == option)
            .map_or(Value::Null, |o| o["surface"].clone())
    };
    for option in ["-nocase", "-indices", "-stride", "-ascii"] {
        assert_eq!(
            gate(&reloaded, option),
            gate(&seeded, option),
            "{option} lost its availability:\n{text}"
        );
    }
}

#[test]
fn invalid_taint_link_is_not_rendered_without_var_write_role() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let entry = registry.get("entry").expect("Tk entry spec");
    let seeded = draft::from_command_spec(entry);
    let mut option = seeded["options"]
        .as_array()
        .expect("entry options")
        .iter()
        .find(|option| str_of(&option["name"]) == "-textvariable")
        .expect("entry -textvariable")
        .clone();
    option["value"]["role"] = json!("Value");
    option["value"]["also_role"] = Value::Null;
    option["value"]["taints_var_write"] = json!(true);
    let mut draft = drafted("probe");
    draft.insert("options".into(), Value::Array(vec![option]));

    let text = render_pack(&[draft], "probe");
    assert!(!text.contains("-taints-var-write"), "{text}");
}

#[test]
fn original_abstract_grammar_roundtrip_keeps_created_class_and_factory_visibilities() {
    crate::install_surfaces();
    // naming.tcloo.original-abstract-manufacturer-public-visibility
    // docs/design/analysis/name-resolution-proofs/tcloo-original-abstract-manufacturer-public-visibility.md
    let registry = tcl_registry::CommandRegistry::build_default();
    let selected = registry.get("oo::abstract").unwrap();
    // Roundtrip the selected semantic data without exporting Native hooks.
    let spec = tcl_registry::CommandSpec {
        name: "AbstractFactory",
        definition_body: selected.definition_body,
        manufacturer_methods: selected.manufacturer_methods,
        ..tcl_registry::CommandSpec::DEFAULT
    };
    let seeded = draft::from_command_spec(&spec);
    assert_eq!(seeded["definition_body"], json!("tcloo-abstract"));
    let (text, losses) = render_pack_reporting(&[seeded], "probe");
    assert!(losses.is_empty(), "{losses:?}");
    let loaded = spectcl::evaluate_pack(&text);
    let imported = &loaded.command("AbstractFactory").unwrap().spec;
    let grammar = imported.definition_body.unwrap();
    for selector in ["create", "new", "createWithNamespace"] {
        assert_eq!(
            grammar.manufacturer(selector).unwrap().visibility,
            tcl_registry::definer::MemberVisibility::Unexported
        );
    }
    assert_eq!(imported.manufacturer_methods, spec.manufacturer_methods);
}

/// The header decides the spelling, and the two never disagree: a pack
/// declaring the newest vocabulary takes `available`, and one rendered
/// under an older declared vocabulary keeps the legacy word — so neither
/// earns the loader's per-site "newer than this pack declares" notice,
/// in either direction.
#[test]
fn the_header_and_the_body_agree_on_their_vocabulary() {
    crate::install_surfaces();
    assert_eq!(DSL_VERSION, tcl_spectcl::NEWEST_VOCABULARY_VERSION);
    let registry = tcl_registry::CommandRegistry::build_default();
    let seeded = draft::from_command_spec(registry.get("lsort").expect("the lsort spec"));

    let newest = render_pack(std::slice::from_ref(&seeded), "probe");
    assert!(
        newest.contains(&format!("speclib probe {DSL_VERSION} {{")),
        "{newest}"
    );
    assert!(newest.contains("available {tcl 8.4-}"), "{newest}");
    assert!(
        !spectcl::evaluate_pack(&newest)
            .notices
            .iter()
            .any(|notice| notice
                .message
                .contains("vocabulary, but this pack declares")),
        "{:#?}",
        spectcl::evaluate_pack(&newest).notices
    );

    let two_zero = render_pack_with_version(std::slice::from_ref(&seeded), "probe", "2.0");
    assert!(two_zero.contains("speclib probe 2.0 {"), "{two_zero}");
    assert!(two_zero.contains("available {tcl 8.4-}"), "{two_zero}");

    let older = render_pack_with_version(&[seeded], "probe", "1.2");
    assert!(older.contains("speclib probe 1.2 {"), "{older}");
    assert!(older.contains("dialects {all-tcl f5-irules}"), "{older}");
    assert!(!older.contains("available {tcl"), "{older}");
    assert!(!older.contains("-available "), "{older}");
    assert!(
        !spectcl::evaluate_pack(&older)
            .notices
            .iter()
            .any(|notice| notice
                .message
                .contains("vocabulary, but this pack declares")),
        "{:#?}",
        spectcl::evaluate_pack(&older).notices
    );
}

/// The rendered rows, end to end, over a real shipped command: the
/// command scope takes the statement spelling and an option takes the
/// flag, and both load back to the very bits the draft held.
/// Every Tk command that refines its
/// subcommand forms round-trips through the pack DSL: the rendered
/// `refine` blocks reload to the same form tables the compiled specs
/// carry. Tk's form sites are the measured blocker the descriptor
/// existed to unblock, so they are what proves it.
#[test]
fn tk_form_refinements_round_trip_through_the_pack_dsl() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let mut checked = 0usize;
    for name in registry.command_names().collect::<Vec<_>>() {
        let Some(spec) = registry.get(name) else {
            continue;
        };
        if spec.required_package != Some("Tk")
            || spec
                .subcommands
                .iter()
                .all(|sub| sub.subcommand_forms.is_empty())
        {
            continue;
        }
        let seeded = draft::from_command_spec(spec);
        let text = render_pack(std::slice::from_ref(&seeded), "tk-forms");
        let pack = spectcl::evaluate_pack(&text);
        let reloaded = pack
            .commands
            .first()
            .unwrap_or_else(|| panic!("`{name}` reloads:\n{text}"))
            .spec;
        for original in spec.subcommands {
            if original.subcommand_forms.is_empty() {
                continue;
            }
            let back = reloaded
                .subcommand(original.name)
                .unwrap_or_else(|| panic!("`{name} {}` reloads", original.name));
            assert_eq!(
                format!("{:?}", back.subcommand_forms),
                format!("{:?}", original.subcommand_forms),
                "`{name} {}` form table",
                original.name
            );
            checked += 1;
        }
    }
    assert!(checked >= 40, "only {checked} Tk form sites round-tripped");
}

#[test]
fn independent_profile_facts_are_retained_or_reported_as_an_explicit_loss() {
    use tcl_lib_itcl::ITCL_GRAMMAR;
    use tcl_registry::definer::{DefinitionBodyGrammar, SNIT_PROFILE};
    const CUSTOM: DefinitionBodyGrammar = DefinitionBodyGrammar {
        profile: SNIT_PROFILE,
        ..ITCL_GRAMMAR
    };
    crate::install_surfaces();
    let seeded = draft::from_command_spec(&tcl_registry::CommandSpec {
        name: "custom_profile",
        definition_body: Some(&CUSTOM),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    assert_eq!(seeded["definition_body"]["profile"], json!("SNIT_PROFILE"));
    let rust = tcl_spec_studio::render_rs::render(&seeded);
    assert!(rust.contains("profile: tcl_registry::definer::SNIT_PROFILE"));
    let (text, losses) = render_pack_reporting(&[seeded], "profile");
    assert!(
        losses
            .iter()
            .any(|loss| loss.key == "definition_body.profile")
    );
    assert!(text.contains("independent") || text.contains("object_system"));
    let loaded = spectcl::evaluate_pack(&text);
    assert!(
        loaded
            .command("custom_profile")
            .unwrap()
            .spec
            .definition_body
            .is_none()
    );
}

#[test]
fn native_object_method_operations_keep_grammar_identity_and_explicit_inline_loss() {
    use tcl_registry::definer::DefinitionBodyGrammar;
    crate::install_surfaces();

    assert_eq!(
        draft::from_command_spec(&tcl_registry::CommandSpec {
            name: "shipped",
            definition_body: Some(tcl_registry::definer::tcloo_grammar().unwrap()),
            ..tcl_registry::CommandSpec::DEFAULT
        })["definition_body"],
        json!("tcloo")
    );
    let mut methods = tcl_registry::definer::tcloo_grammar()
        .unwrap()
        .builtin_object_methods
        .to_vec();
    let original = methods
        .iter_mut()
        .find(|method| method.operation.is_some())
        .expect("a shipped native object-method operation");
    original.detail = "custom object method";
    let grammar = Box::leak(Box::new(DefinitionBodyGrammar {
        builtin_object_methods: Box::leak(methods.clone().into_boxed_slice()),
        ..*tcl_registry::definer::tcloo_grammar().unwrap()
    }));
    let seeded = draft::from_command_spec(&tcl_registry::CommandSpec {
        name: "custom",
        definition_body: Some(grammar),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    assert!(seeded["definition_body"].is_object());
    assert!(
        seeded["definition_body"]["builtin_object_methods"]
            .as_array()
            .unwrap()
            .iter()
            .any(|method| !method["operation"].is_null())
    );
    let (text, losses) = render_pack_reporting(&[seeded], "probe");
    assert!(losses.iter().any(|loss| loss.key == "definition_body"));
    assert!(text.contains("Only an exact shipped grammar name preserves them"));
    let loaded = spectcl::evaluate_pack(&text);
    assert!(
        loaded
            .command("custom")
            .unwrap()
            .spec
            .definition_body
            .is_none()
    );

    let mut methods = tcl_registry::definer::tcloo_grammar()
        .unwrap()
        .builtin_object_methods
        .to_vec();
    for method in &mut methods {
        method.operation = None;
    }
    let without_operation = Box::leak(Box::new(DefinitionBodyGrammar {
        builtin_object_methods: Box::leak(methods.into_boxed_slice()),
        ..*tcl_registry::definer::tcloo_grammar().unwrap()
    }));
    let seeded = draft::from_command_spec(&tcl_registry::CommandSpec {
        name: "metadata",
        definition_body: Some(without_operation),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    assert!(
        seeded["definition_body"].is_object(),
        "a missing native operation cannot be identified as the shipped grammar"
    );
}
