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

//! iRules legality by event, top-level declarations, sink commands and XC translatability flags.

use tcl_dialect::model::{Family, SpecSurface, SurfaceLayer, SurfaceQuery};
use tcl_registry::source_configuration_reference::{
    AuthoredSourceConfigurationReference, ConfigurationObjectFamily,
};
use tcl_registry::{Arity, CommandRegistry, InvocationWord};

#[test]
fn irules_command_legality_matrix() {
    use tcl_registry::events::EventRegistry;
    use tcl_registry::profiles::ProfileRegistry;
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    reg.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    let events = EventRegistry::build();
    let profiles = ProfileRegistry::build();
    // HTTP::respond is satisfied in HTTP_REQUEST (HTTP profile implied) but
    // not in the L4 CLIENT_ACCEPTED event.
    assert!(reg.is_irules_command_legal_in_event(
        "HTTP::respond",
        "HTTP_REQUEST",
        &events,
        &profiles
    ));
    assert!(!reg.is_irules_command_legal_in_event(
        "HTTP::respond",
        "CLIENT_ACCEPTED",
        &events,
        &profiles
    ));
    // An unknown event is illegal for every command.
    assert!(!reg.is_irules_command_legal_in_event(
        "HTTP::respond",
        "NOT_AN_EVENT",
        &events,
        &profiles
    ));
    // HA::status is explicitly excluded from RULE_INIT.
    assert!(!reg.is_irules_command_legal_in_event("HA::status", "RULE_INIT", &events, &profiles));

    // The inverse list is sorted and reflects the same matrix.
    let evs = reg.irules_events_for_command("HTTP::respond", &events, &profiles);
    assert!(evs.contains(&"HTTP_REQUEST"));
    assert!(!evs.contains(&"CLIENT_ACCEPTED"));
    assert!(
        evs.windows(2).all(|w| w[0] <= w[1]),
        "events must be sorted"
    );
}

#[test]
fn irules_placement_contract_owns_declaration_and_execution_contexts() {
    use tcl_registry::events::{
        IrulesCommandPlacement as Placement, IrulesExecutionContext as Ctx,
    };
    crate::install_surfaces();

    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for declaration in ["when", "proc", "timing", "priority"] {
        assert_eq!(
            registry.irules_command_placement(declaration, Ctx::TopLevel),
            Placement::Allowed,
            "{declaration} is an iRules top-level declaration"
        );
        assert_eq!(
            registry.irules_command_placement(declaration, Ctx::EventBody),
            Placement::RequiresTopLevel,
            "{declaration} cannot be nested in an event"
        );
        assert_eq!(
            registry.irules_command_placement(declaration, Ctx::ProcedureBody),
            Placement::RequiresTopLevel,
            "{declaration} cannot be nested in a proc"
        );
    }
    for executable in ["set", "HTTP::uri", "call", "user_proc"] {
        assert_eq!(
            registry.irules_command_placement(executable, Ctx::TopLevel),
            Placement::RequiresEventOrProcedure,
            "{executable} cannot execute at iRules top level"
        );
        assert_eq!(
            registry.irules_command_placement(executable, Ctx::EventBody),
            Placement::Allowed
        );
        assert_eq!(
            registry.irules_command_placement(executable, Ctx::ProcedureBody),
            Placement::Allowed
        );
    }
}

#[test]
fn irules_declaration_owner_requires_braced_source_bodies() {
    use tcl_registry::events::IrulesTopLevelDeclaration as Declaration;
    crate::install_surfaces();

    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let events = tcl_registry::events::EventRegistry::build();
    let declaration = |name: &str, args: &[&str]| {
        let body_index = if name == "proc" {
            2
        } else {
            args.len().saturating_sub(1)
        };
        let tokens = args
            .iter()
            .enumerate()
            .map(|(index, _)| {
                tcl_lexer::Token::new(
                    if index == body_index {
                        tcl_lexer::TokenType::Str
                    } else {
                        tcl_lexer::TokenType::Esc
                    },
                    tcl_lexer::Span::empty(0),
                )
            })
            .collect::<Vec<_>>();
        let single = vec![true; args.len()];
        let closed = tokens
            .iter()
            .map(|token| token.kind == tcl_lexer::TokenType::Str)
            .collect::<Vec<_>>();
        registry.irules_top_level_declaration(
            name,
            tcl_registry::events::IrulesDeclarationArguments::new(args, &tokens, &single, &closed)
                .expect("parallel source-word views"),
            &events,
        )
    };
    assert!(matches!(
        declaration("when", &["HTTP_REQUEST", "set x 1"]),
        Some(Declaration::Event { .. })
    ));
    assert!(matches!(
        declaration("::when", &["HTTP_REQUEST", "set x 1"]),
        Some(Declaration::Event { .. })
    ));
    assert!(declaration("when", &["BOGUS_EVENT", "pool x"]).is_none());
    for valid in [
        &["HTTP_REQUEST", "body"][..],
        &["HTTP_REQUEST", "priority", "100", "body"][..],
        &["HTTP_REQUEST", "timing", "on", "body"][..],
        &[
            "HTTP_REQUEST",
            "priority",
            "100",
            "timing",
            "disable",
            "body",
        ][..],
        &["HTTP_REQUEST", "priority", "0", "body"][..],
        &["HTTP_REQUEST", "priority", "1000", "body"][..],
        &["HTTP_REQUEST", "timing", "on", "priority", "100", "body"][..],
    ] {
        assert!(declaration("when", valid).is_some());
    }
    for invalid in [
        &["HTTP_REQUEST"][..],
        &["HTTP_REQUEST", "body", "trailing"][..],
        &["HTTP_REQUEST", "priority", "bad", "body"][..],
        &["HTTP_REQUEST", "priority", "-1", "body"][..],
        &["HTTP_REQUEST", "priority", "1001", "body"][..],
        &["HTTP_REQUEST", "timing", "maybe", "body"][..],
        &["HTTP_REQUEST", "priority", "1", "priority", "2", "body"][..],
        &["HTTP_REQUEST", "timing", "on", "timing", "off", "body"][..],
        &["HTTP_REQUEST", "timing", "on", "priority", "1001", "body"][..],
    ] {
        assert!(declaration("when", invalid).is_none());
    }
    assert!(matches!(
        declaration("proc", &["p", "", "return"]),
        Some(Declaration::Procedure { .. })
    ));
    for value in ["0", "500", "1000"] {
        assert_eq!(
            declaration("priority", &[value]),
            Some(Declaration::Priority {
                value: value.parse().unwrap()
            })
        );
    }
    for invalid in ["-1", "1001", "bad"] {
        assert!(declaration("priority", &[invalid]).is_none());
    }
    assert_eq!(
        declaration("timing", &["enable"]),
        Some(Declaration::Timing { enabled: true })
    );
    for malformed in [&["p", ""][..], &["p", "", "return", "extra"][..]] {
        assert!(declaration("proc", malformed).is_none());
    }
}

#[test]
fn irules_declaration_owner_rejects_bare_and_quoted_source_bodies() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for (name, args, body_index) in [
        ("when", &["HTTP_REQUEST", "set x 1"][..], 1),
        ("proc", &["p", "", "return"][..], 2),
    ] {
        let mut tokens =
            vec![
                tcl_lexer::Token::new(tcl_lexer::TokenType::Esc, tcl_lexer::Span::empty(0),);
                args.len()
            ];
        let single = vec![true; args.len()];
        let closed = vec![false; args.len()];
        for (kind, in_quote) in [
            (tcl_lexer::TokenType::Esc, false),
            (tcl_lexer::TokenType::Esc, true),
            // Lexer recovery uses Str for `{body` at EOF; the separate
            // closed-brace fact must keep it out of declarations too.
            (tcl_lexer::TokenType::Str, false),
        ] {
            tokens[body_index] = tcl_lexer::Token {
                kind,
                in_quote,
                ..tokens[body_index]
            };
            let arguments = tcl_registry::events::IrulesDeclarationArguments::new(
                args, &tokens, &single, &closed,
            )
            .expect("parallel source-word views");
            assert!(
                registry
                    .irules_top_level_declaration_shape(name, arguments)
                    .is_none(),
                "{name} must reject a non-closed-braced body"
            );
        }
    }
}

#[test]
fn irules_sink_commands_carry_structural_options() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();

    let respond = reg.get("HTTP::respond").expect("HTTP::respond loaded");
    let opts: Vec<&str> = respond.options.iter().map(|o| o.name).collect();
    // Option set follows the reference standard:
    // -version/-content/-ifile/
    // -noserver/-reset. (`-status` is the positional status arg.)
    assert!(
        opts.contains(&"-version")
            && opts.contains(&"-content")
            && opts.contains(&"-noserver")
            && opts.contains(&"-reset"),
        "HTTP::respond options {opts:?} should include -version / -content / -noserver / -reset",
    );
    let noserver = respond
        .options
        .iter()
        .find(|o| o.name == "-noserver")
        .unwrap();
    assert!(!noserver.takes_value());
    let version = respond
        .options
        .iter()
        .find(|o| o.name == "-version")
        .unwrap();
    assert!(version.takes_value());

    let header = reg.get("HTTP::header").expect("HTTP::header loaded");
    let header_opts: Vec<&str> = header.options.iter().map(|o| o.name).collect();
    assert!(
        header_opts.contains(&"-noupdate"),
        "HTTP::header options {header_opts:?} should include -noupdate",
    );
}

#[test]
fn xc_translatability_helpers_read_spec_flags() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();

    // `xc_translatable: Some(false)` → never translatable (consumed by the
    // `f5-xc` translator's XC300 branch).
    assert!(reg.is_xc_never_translatable("eval"));
    assert!(!reg.is_xc_translatable_override("eval"));

    // `xc_translatable: Some(true)` → translatable override despite an
    // otherwise-untranslatable namespace prefix (e.g. `IP::`, `ASM::`).
    assert!(reg.is_xc_translatable_override("IP::client_addr"));
    assert!(!reg.is_xc_never_translatable("IP::client_addr"));

    // Commands with no `xc_translatable` flag report neither.
    assert!(!reg.is_xc_never_translatable("set"));
    assert!(!reg.is_xc_translatable_override("set"));
    // An unknown command name is safely neither.
    assert!(!reg.is_xc_never_translatable("no_such_command_xyz"));
    assert!(!reg.is_xc_translatable_override("no_such_command_xyz"));
}

#[test]
fn load_irules_dialect() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    assert!(reg.get("HTTP::header").is_none()); // not loaded yet
    reg.load_irules();
    assert!(reg.get("HTTP::header").is_some());
    assert!(reg.len() > 200); // should have 1000+ commands now
}

#[test]
fn irules_command_has_irules_dialect() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();
    let spec = reg.get("HTTP::header").unwrap();
    assert_eq!(spec.surface, Some(SpecSurface::IRULES));
}

#[test]
fn irules_idempotent_load() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();
    let count1 = reg.len();
    reg.load_irules(); // second load should be no-op
    assert_eq!(reg.len(), count1);
}

#[test]
fn resolve_invocation_exposes_subcommand_effects_through_one_semantic_view() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();
    let args = ["insert", "x-demo", "value"];
    let resolved = reg
        .resolve_invocation(
            "HTTP::header",
            &args,
            Some(SurfaceQuery::any_release(Family::F5Irules)),
        )
        .expect("HTTP::header insert resolves in the iRules dialect");

    // No source evidence closes an iRules command (issue #1712).
    assert!(!resolved.facts().is_pure());
    assert_eq!(resolved.semantics.side_effects.lower_bound().len(), 1);
    let effect = resolved.semantics.side_effects.lower_bound()[0];
    assert_eq!(
        effect.target,
        tcl_registry::side_effects::SideEffectTarget::HttpHeader
    );
    assert!(effect.reads);
    assert!(effect.writes);
}

#[test]
fn http_header_uses_exact_keywords_and_resolves_both_write_forms() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let query = Some(SurfaceQuery::any_release(Family::F5Irules));
    for (args, subcommand, writes) in [
        (&["X-Probe"][..], None, false),
        (&["value", "X-Probe"][..], Some("value"), false),
        (&["va", "Host"][..], None, true),
        (&["VALUE", "Host"][..], None, true),
        (&["X-Probe", "new"][..], None, true),
        (&["value", "Host", "new"][..], Some("value"), true),
    ] {
        let invocation = registry
            .resolve_invocation("HTTP::header", args, query)
            .unwrap();
        assert_eq!(
            invocation
                .authored_source_descriptors()
                .subcommand
                .map(|sub| sub.name),
            subcommand,
            "{args:?}"
        );
        assert!(invocation.authored_source_subcommand_diagnostic().is_none());
        assert!(invocation.authored_source_arity().is_some());
        let effects = invocation.semantics.side_effects.lower_bound();
        assert_eq!(effects.len(), 1);
        let effect = effects[0];
        assert_eq!(
            effect.target,
            tcl_registry::side_effects::SideEffectTarget::HttpHeader
        );
        assert_eq!(effect.writes, writes, "{args:?}");
        assert_eq!(invocation.semantics.mutator, writes, "{args:?}");
        assert_eq!(effect.reads, !writes, "{args:?}");
    }

    for args in [
        &["Authorization", "opaque"][..],
        &["value", "Authorization", "opaque"][..],
        &["insert", "Authorization", "opaque"][..],
    ] {
        let write_secret = registry
            .resolve_invocation("HTTP::header", args, query)
            .unwrap();
        assert_eq!(write_secret.authored_source_credential_arguments().len(), 1);
        assert!(write_secret.header_write_arguments().is_some());
        if args.first() != Some(&"insert") {
            assert!(write_secret.facts().taint_source.is_none());
        }
    }
}

#[test]
fn matchclass_retains_the_deprecated_three_operand_form() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let query = Some(SurfaceQuery::any_release(Family::F5Irules));
    let invocation = registry
        .resolve_invocation("matchclass", &["probe", "equals", "/Common/example"], query)
        .unwrap();
    let signature = invocation.authored_source_arity().unwrap();
    assert_eq!(signature.arity, Arity::exact(3));
    assert_eq!(signature.command.deprecated_replacement, Some("class"));
}

/// The remote-method relation is registry data on the iRules surface, so
/// it exists there and nowhere else. A consumer asking the registry —
/// rather than naming `ILX::call` — is what makes the dialect gate
/// automatic.
#[test]
fn remote_method_commands_are_an_irules_only_surface() {
    crate::install_surfaces();
    let plain = CommandRegistry::build_default();
    assert!(
        plain.remote_method_commands().is_empty(),
        "stock Tcl has no cross-language RPC commands"
    );
    assert!(plain.remote_method("ILX::call").is_none());

    let mut irules = CommandRegistry::build_default();
    irules.load_irules();
    assert_eq!(
        irules.remote_method_commands(),
        vec!["ILX::call", "ILX::init", "ILX::notify"]
    );
    // The explicitly-global spelling is the same command.
    assert!(irules.remote_method("::ILX::call").is_some());
    assert!(
        irules
            .remote_method("ILX::init")
            .is_some_and(|role| role.opens_handle().is_some())
    );
    assert!(
        irules
            .remote_method("ILX::notify")
            .is_some_and(|role| role.calls_method().is_some())
    );
}

/// The answer is per dialect, because the command table is: `HTTP::uri`
/// exists for iRules and nowhere else.
#[test]
fn declares_command_at_is_dialect_specific() {
    crate::install_surfaces();
    assert!(
        tcl_registry::model::ingress::static_context_for("f5-irules")
            .commands()
            .declares_command_at("HTTP::uri"),
        "iRules declares HTTP::uri",
    );
    assert!(
        !tcl_registry::model::ingress::static_context_for("tcl9.0")
            .commands()
            .declares_command_at("HTTP::uri"),
        "plain Tcl does not",
    );
}

/// iRules `when` event handler bodies are structural.
#[test]
fn body_kind_irules_when_structural() {
    use tcl_registry::body_kind::BodyKind;
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();
    assert_eq!(reg.get("when").unwrap().body_kind, BodyKind::Structural);
}

#[test]
fn platform_bindings_require_the_selected_native_ambient_profile() {
    crate::install_surfaces();
    for (profile_name, commands) in [
        ("f5-irules", &["::HTTP2::header"][..]),
        (
            "f5-tmsh",
            &["::tmsh::create", "::tmsh::list", "::tmsh::log"][..],
        ),
    ] {
        let owner = tcl_registry::model::ingress::static_context_for(profile_name);
        let registry = owner.commands();
        let profile = registry.profile().expect("selected platform profile");
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        let semantics = registry.effective_semantics_for_dialect(dialect);
        for command in commands {
            assert!(
                semantics.binding_names().contains(*command),
                "{profile_name}: {command}"
            );
        }
        assert!(!semantics.binding_names().contains("::snit::type"));
        let other = registry.effective_semantics_for_dialect(
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6),
        );
        for command in commands {
            assert!(
                !other.binding_names().contains(*command),
                "foreign profile: {command}"
            );
        }
    }
}

#[test]
fn a_shipped_hook_is_found_on_the_surface_that_ships_its_command() {
    use tcl_registry::native_argument_role_hook::{
        NativeArgumentRoleHook, shipped_native_argument_role_hook,
    };
    crate::install_surfaces();
    // `when` is the iRules pack's own; the default registry has no such
    // command, and `binary scan` is in it.
    assert!(CommandRegistry::build_default().get("when").is_none());
    for (id, found) in [
        ("when::arg_role_count_resolver", true),
        ("binary::scan::arg_role_count_resolver", true),
        ("when::arg_role_layout_resolver", false),
        ("no_such_command::arg_role_count_resolver", false),
    ] {
        assert_eq!(
            matches!(
                shipped_native_argument_role_hook(id),
                Some(NativeArgumentRoleHook::Count(_))
            ),
            found,
            "{id}"
        );
    }
}

#[test]
fn successful_handler_metadata_does_not_depend_on_vendor_compiler_selection() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let dialect =
        tcl_native_model::InvocationDialect::of_profile(tcl_dialect::DialectProfile::irules());
    for (head, words) in [
        ("IP::client_addr", vec![]),
        ("append", vec!["::counter", "x"]),
        ("unset", vec!["::counter"]),
        ("array", vec!["set", "::items", "a 1"]),
        ("scan", vec!["value", "%s", "::parsed"]),
        ("catch", vec!["set x 1", "::err"]),
    ] {
        let facts = registry
            .resolve_invocation(head, &words, registry.own_surface_query())
            .unwrap()
            .facts();
        let arguments = tcl_registry::InvocationArguments::literals(&words).with_dialect(dialect);
        assert!(
            facts
                .successful_handler_effects(arguments, tcl_registry::VariableAliasFrame::Procedure)
                .is_some(),
            "{head}"
        );
        assert!(facts.successful_handler.is_some(), "{head}");
        if head != "IP::client_addr" {
            assert!(
                facts
                    .successful_handler_effects(
                        arguments,
                        tcl_registry::VariableAliasFrame::Unknown
                    )
                    .is_none(),
                "{head}: unknown frame cannot license address transfer"
            );
        }
    }
}

#[test]
fn original_rule_operand_uses_actual_traits_options_and_cardinality() {
    crate::install_surfaces();
    // Implementation contract: naming.consumer.original-rule-reference-candidates
    // docs/design/analysis/name-resolution-proofs/original-rule-reference-candidates.md
    let context = tcl_registry::model::ingress::static_context_for("f5-irules");
    let select = |head, arguments: &[InvocationWord<'_>]| {
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(InvocationWord::Literal(head), arguments),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .and_then(|selected| selected.authored_source_rule_procedure_operand())
    };
    assert_eq!(
        select(
            "call",
            &[InvocationWord::Literal("Lib::one"), InvocationWord::Dynamic]
        ),
        Some(0)
    );
    assert_eq!(
        select(
            "call",
            &[
                InvocationWord::Literal("-debug"),
                InvocationWord::Literal("Lib::one")
            ]
        ),
        Some(1)
    );
    assert_eq!(select("call", &[InvocationWord::Expanded]), None);
    assert_eq!(select("call", &[]), None);
    assert_eq!(select("puts", &[InvocationWord::Literal("Lib::one")]), None);
}

#[test]
fn selected_getter_normal_contract_does_not_leak_to_mutator_or_channel_forms() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let dialect =
        tcl_native_model::InvocationDialect::of_profile(tcl_dialect::DialectProfile::irules());
    for values in [&[][..], &["100"][..]] {
        let invocation = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::literals("TCP::payload", values)
                    .with_dialect(dialect),
                registry.own_surface_query(),
            )
            .resolved()
            .unwrap();
        assert_eq!(
            invocation.facts().successful_handler,
            Some(tcl_registry::native_compilation::SuccessfulHandlerSpec::Leaf)
        );
        assert!(
            !invocation
                .facts_after_success()
                .effects
                .requires_world_barrier()
        );
        assert!(invocation.facts().native_compilation.is_none());
    }
    let replace = registry
        .resolve_invocation(
            "TCP::payload",
            &["replace", "0", "1", "data"],
            registry.own_surface_query(),
        )
        .unwrap();
    assert!(replace.facts().successful_handler.is_none());
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let current = registry
        .resolve_invocation("pid", &[], registry.own_surface_query())
        .unwrap();
    assert_eq!(
        current.facts().successful_handler,
        Some(tcl_registry::native_compilation::SuccessfulHandlerSpec::Leaf)
    );
    let channel = registry
        .resolve_invocation("pid", &["channel"], registry.own_surface_query())
        .unwrap();
    assert!(channel.facts().successful_handler.is_none());
}

fn project(args: &[InvocationWord<'_>]) -> Option<AuthoredSourceConfigurationReference> {
    let context = tcl_registry::model::ingress::static_context_for("f5-irules");
    tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
        context.commands().facts(),
        Some(context.context()),
        tcl_registry::InvocationWords::structured(InvocationWord::Literal("class"), args),
        tcl_dialect::model::InvocationRealm::RuleLoader,
    )
    .resolved()
    .and_then(|selected| selected.authored_source_configuration_reference_operand())
}

#[test]
fn selected_configuration_layout_keeps_unknown_item_and_original_ordinal() {
    use InvocationWord::{Dynamic, DynamicNonOption, Literal};
    crate::install_surfaces();
    for (args, argument, selection_unknown) in [
        (
            vec![Literal("match"), Dynamic, Literal("equals"), Literal("dg")],
            3,
            true,
        ),
        (
            vec![
                Literal("match"),
                Literal("--"),
                Dynamic,
                Literal("equals"),
                Literal("dg"),
            ],
            4,
            false,
        ),
        (
            vec![
                Literal("match"),
                Literal("-nocase"),
                Dynamic,
                Literal("equals"),
                Literal("dg"),
            ],
            4,
            true,
        ),
        (
            vec![
                Literal("match"),
                DynamicNonOption,
                Literal("equals"),
                Literal("dg"),
            ],
            3,
            false,
        ),
    ] {
        assert_eq!(
            project(&args),
            Some(AuthoredSourceConfigurationReference {
                argument,
                comparison_item: Some(argument - 2),
                family: ConfigurationObjectFamily::DataGroup,
                selection_unknown,
            })
        );
    }
    assert_eq!(
        project(&[Literal("search"), Literal("dg"), Literal("equals"), Dynamic]),
        Some(AuthoredSourceConfigurationReference {
            argument: 1,
            comparison_item: Some(3),
            family: ConfigurationObjectFamily::DataGroup,
            selection_unknown: false,
        })
    );
    for operator in [
        "contains",
        "starts_with",
        "ends_with",
        "equals",
        "matches_glob",
        "matches_regex",
    ] {
        assert!(project(&[Literal("match"), Dynamic, Literal(operator), Literal("dg")]).is_some());
    }
}

#[test]
fn lookup_layout_keeps_literal_group_after_dynamic_key() {
    use InvocationWord::{Dynamic, Literal};
    crate::install_surfaces();
    // Implementation contract: naming.consumer.original-source-attachment-candidates
    // docs/design/analysis/name-resolution-proofs/original-source-attachment-candidates.md
    assert_eq!(
        project(&[Literal("lookup"), Dynamic, Literal("uri_redirect_map")]),
        Some(AuthoredSourceConfigurationReference {
            argument: 2,
            comparison_item: None,
            family: ConfigurationObjectFamily::DataGroup,
            selection_unknown: false,
        })
    );
    assert_eq!(
        project(&[Literal("lookup"), Dynamic, Dynamic]),
        None,
        "a dynamic data-group operand is not a literal source candidate"
    );
    assert_eq!(project(&[Literal("lookup"), Dynamic]), None);
    assert_eq!(
        project(&[
            Literal("lookup"),
            Dynamic,
            Literal("uri_redirect_map"),
            Literal("extra")
        ]),
        None,
        "extra lookup arguments are outside the selected exact schema"
    );
    assert_eq!(
        project(&[
            Literal("lookup"),
            InvocationWord::Opaque,
            Literal("uri_redirect_map")
        ]),
        None,
        "an opaque key without exactly one argv entry cannot anchor the target"
    );
}

#[test]
fn selected_configuration_layout_declines_unknown_control_and_cardinality() {
    use InvocationWord::{Dynamic, Expanded, Literal, Opaque};
    crate::install_surfaces();
    for args in [
        vec![Dynamic, Literal("x"), Literal("equals"), Literal("dg")],
        vec![Literal("search"), Dynamic, Literal("equals"), Literal("dg")],
        vec![Literal("match"), Dynamic, Dynamic, Literal("dg")],
        vec![Literal("match"), Dynamic, Literal("equals"), Dynamic],
        vec![Literal("match"), Dynamic, Literal("bogus"), Literal("dg")],
        vec![Literal("match"), Dynamic, Literal("equals")],
        vec![
            Literal("match"),
            Dynamic,
            Literal("equals"),
            Literal("dg"),
            Literal("extra"),
        ],
        vec![
            Literal("match"),
            Literal("-unknown"),
            Dynamic,
            Literal("equals"),
            Literal("dg"),
        ],
        vec![
            Literal("match"),
            Dynamic,
            Dynamic,
            Literal("equals"),
            Literal("dg"),
        ],
        vec![Literal("match"), Expanded, Literal("equals"), Literal("dg")],
        vec![Literal("match"), Opaque, Literal("equals"), Literal("dg")],
        vec![
            Literal("match"),
            Dynamic,
            Literal("equals"),
            Literal("dg\0tail"),
        ],
    ] {
        assert_eq!(project(&args), None, "{args:?}");
    }
}
