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

#[cfg(test)]
mod tests {
    use tcl_native_model::InvocationDialect;
    use tcl_registry::CompletionCode;
    use tcl_registry::completion_route::*;
    use tcl_registry::{CommandRegistry, InvocationArguments};

    fn route(words: &[&str], dialect: InvocationDialect) -> InvocationCompletionRoute {
        CommandRegistry::build_default()
            .invocation_completion_route(
                "return",
                InvocationArguments::literals(words).with_dialect(dialect),
                dialect.authoring_query(),
            )
            .expect("core return descriptor")
    }

    #[test]
    fn source_return_envelope_retains_original_grammar_without_native_admission() {
        super::super::install_surfaces();
        use tcl_registry::InvocationWord::{Dynamic, Expanded, Literal};
        use tcl_registry::world_effect::WorldStateDomain;
        let registry = CommandRegistry::build_default();
        for version in tcl_dialect::TclVersion::ALL {
            let profile =
                tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
            let dialect = InvocationDialect::of_profile(profile);
            for arguments in [
                vec![Dynamic],
                vec![Literal("-code"), Literal("ok"), Dynamic],
            ] {
                let resolution = registry.resolve_structured_invocation(
                    tcl_registry::InvocationWords::structured(Literal("return"), &arguments),
                    dialect.authoring_query(),
                );
                let selected = resolution.resolved().unwrap();
                assert!(selected.effects().requires_world_barrier());
                let (effects, transitions) =
                    selected.authored_source_effects_and_state_transitions(dialect);
                assert!(!effects.requires_world_barrier());
                assert_eq!(transitions.facts().len(), 0);
                assert_eq!(
                    effects
                        .accesses()
                        .iter()
                        .map(|access| access.domain)
                        .collect::<Vec<_>>(),
                    [
                        WorldStateDomain::InterpreterResult,
                        WorldStateDomain::CompletionState
                    ]
                );
                // The lenient profile names no grammar, but every release
                // reads these words alike: no error state is written (tclsh
                // 8.4 to 9.1 leave `::errorCode` and `::errorInfo` as set).
                let unanimous =
                    InvocationDialect::of_profile(tcl_dialect::DialectProfile::plain_tcl());
                let (effects, transitions) =
                    selected.authored_source_effects_and_state_transitions(unanimous);
                assert!(!effects.requires_world_barrier());
                assert_eq!(transitions.facts().len(), 0);
            }
            for arguments in [
                vec![Literal("-code"), Literal("error"), Dynamic],
                vec![Literal("-code"), Dynamic, Dynamic],
                vec![Expanded],
            ] {
                let resolution = registry.resolve_structured_invocation(
                    tcl_registry::InvocationWords::structured(Literal("return"), &arguments),
                    dialect.authoring_query(),
                );
                let selected = resolution.resolved().unwrap();
                let (effects, transitions) =
                    selected.authored_source_effects_and_state_transitions(dialect);
                assert!(effects.requires_world_barrier());
                assert!(
                    tcl_registry::StateTransitionDomain::ALL
                        .iter()
                        .all(|domain| transitions.widens(*domain))
                );
            }
        }
    }

    #[test]
    fn legacy_return_effects_keep_the_actual_availability_surface() {
        super::super::install_surfaces();
        use tcl_registry::InvocationWord::{Dynamic, Literal};
        use tcl_registry::side_effects::SideEffectTarget;
        use tcl_registry::world_effect::WorldStateDomain;
        let registry = CommandRegistry::build_default();
        let arguments = [Dynamic];
        let words = tcl_registry::InvocationWords::structured(Literal("return"), &arguments);
        let event_control = |effects: &tcl_registry::EffectFootprint| {
            effects
                .legacy()
                .side_effects
                .iter()
                .any(|effect| effect.target == SideEffectTarget::EventControl)
        };
        for version in tcl_dialect::TclVersion::ALL {
            let profile =
                tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
            let dialect = InvocationDialect::of_profile(profile);
            let resolution =
                registry.resolve_structured_invocation(words, dialect.authoring_query());
            let selected = resolution.resolved().unwrap();
            assert!(!event_control(&selected.effects()));
            let (effects, transitions) =
                selected.authored_source_effects_and_state_transitions(dialect);
            assert!(!event_control(&effects));
            assert_eq!(transitions.facts().len(), 0);
            assert_eq!(
                effects
                    .accesses()
                    .iter()
                    .map(|access| access.domain)
                    .collect::<Vec<_>>(),
                [
                    WorldStateDomain::InterpreterResult,
                    WorldStateDomain::CompletionState
                ]
            );
        }
        let profile = tcl_dialect::DialectProfile::find("f5-irules").unwrap();
        let dialect = InvocationDialect::of_profile(profile);
        let resolution = registry.resolve_structured_invocation(words, dialect.authoring_query());
        let selected = resolution.resolved().unwrap();
        assert!(event_control(&selected.effects()));
        assert!(event_control(
            &selected
                .authored_source_effects_and_state_transitions(dialect)
                .0
        ));
        let resolution = registry.resolve_structured_invocation(words, None);
        let selected = resolution.resolved().unwrap();
        let grammar =
            InvocationDialect::of_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
        assert!(event_control(&selected.effects()));
        assert!(event_control(
            &selected
                .authored_source_effects_and_state_transitions(grammar)
                .0
        ));
    }

    #[test]
    fn return_state_envelope_preserves_error_observers_and_dynamic_results() {
        super::super::install_surfaces();
        use tcl_registry::InvocationWord::{Dynamic, Literal};
        use tcl_registry::registry::native_return_state_effect;
        use tcl_registry::world_effect::WorldStateDomain;
        // Implementation contract: naming.registry.return-identity-effect-coverage
        // docs/design/analysis/name-resolution-proofs/return-identity-effect-coverage.md
        let registry = CommandRegistry::build_default();
        let selected = registry.get("return").expect("core return spec");
        let descriptor = selected
            .world_effects
            .stated()
            .expect("authored native return storage");
        let transitions = selected
            .state_transitions
            .stated()
            .expect("independent native return identity effects");
        for version in tcl_dialect::TclVersion::ALL {
            let dialect = InvocationDialect::for_version(version);
            for words in [
                vec![Dynamic],
                vec![Literal("-code"), Literal("ok"), Dynamic],
                vec![
                    Literal("-code"),
                    Literal("ok"),
                    Literal("-errorinfo"),
                    Literal("unused"),
                    Dynamic,
                ],
            ] {
                let args = InvocationArguments::structured(&words).with_dialect(dialect);
                assert_eq!(
                    native_return_state_effect(args),
                    ReturnStateEffect::ResultAndCompletion
                );
                let effects = descriptor.resolve(args);
                assert!(!effects.requires_world_barrier());
                assert_eq!(transitions.resolve(args).facts().len(), 0);
                assert_eq!(
                    effects
                        .accesses()
                        .iter()
                        .map(|access| access.domain)
                        .collect::<Vec<_>>(),
                    vec![
                        WorldStateDomain::InterpreterResult,
                        WorldStateDomain::CompletionState
                    ]
                );
            }
            for words in [
                vec![Literal("-code"), Literal("error"), Dynamic],
                vec![Literal("-code"), Dynamic, Dynamic],
                vec![Literal("-code"), Literal("invalid"), Dynamic],
                vec![Literal("-code"), Literal("break"), Dynamic],
                vec![Literal("-level"), Dynamic, Dynamic],
            ] {
                let args = InvocationArguments::structured(&words).with_dialect(dialect);
                assert_eq!(
                    native_return_state_effect(args),
                    ReturnStateEffect::MayMaterialiseError
                );
                assert!(descriptor.resolve(args).requires_world_barrier());
                let unresolved = transitions.resolve(args);
                assert!(
                    tcl_registry::StateTransitionDomain::ALL
                        .iter()
                        .all(|domain| unresolved.widens(*domain))
                );
                assert!(unresolved.facts().iter().all(|fact| {
                    fact.commit
                        == tcl_registry::StateTransitionCommit::MayCommitBeforeAbruptCompletion
                }));
            }
        }
        assert_eq!(
            native_return_state_effect(InvocationArguments::literals(&["value"])),
            ReturnStateEffect::MayMaterialiseError
        );
        let unavailable = transitions.resolve(InvocationArguments::literals(&["value"]));
        assert!(
            tcl_registry::StateTransitionDomain::ALL
                .iter()
                .all(|domain| unavailable.widens(*domain))
        );
    }

    #[test]
    fn authored_native_error_domains_stay_abrupt_at_procedure_boundaries() {
        super::super::install_surfaces();
        let registry = CommandRegistry::build_default();
        let dialect = InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
        for (name, arguments) in [
            ("set", vec!["x", "1"]),
            ("incr", vec!["x"]),
            ("global", vec!["x"]),
            ("upvar", vec!["0", "x", "alias"]),
            ("proc", vec!["f", "", "return -code 7"]),
            ("rename", vec!["f", "g"]),
        ] {
            let route = registry
                .invocation_completion_route(
                    name,
                    InvocationArguments::literals(&arguments).with_dialect(dialect),
                    dialect.authoring_query(),
                )
                .expect("authored native descriptor");
            assert!(route.normal_possible(), "{name}");
            assert!(route.abrupt_possible(), "{name}");
            assert_eq!(
                route.alternatives(),
                vec![
                    InvocationCompletionRoute::Tcl(CompletionCode::Ok),
                    InvocationCompletionRoute::Tcl(CompletionCode::Error),
                ],
                "{name}"
            );
            let error = route.alternatives()[1];
            assert!(
                !error
                    .through_procedure_boundary_in(Some(dialect))
                    .normal_possible()
            );
        }
    }

    #[test]
    fn tail_scheduling_uses_the_actual_native_code_and_activation() {
        super::super::install_surfaces();
        use tcl_registry::{CommandRegistry, InvocationArguments, VariableAliasFrame};
        let registry = CommandRegistry::build_default();
        for (dialect, code, empty) in [
            (
                tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6),
                CompletionCode::Return,
                false,
            ),
            (
                tcl_native_model::InvocationDialect::of_point(
                    tcl_dialect::model::DialectPoint::canonical(
                        tcl_dialect::model::Release::JIM_0_84,
                    ),
                ),
                CompletionCode::Other(7),
                true,
            ),
        ] {
            let args = InvocationArguments::literals(&["target"]).with_dialect(dialect);
            let route = registry
                .invocation_completion_route("tailcall", args, None)
                .unwrap();
            assert_eq!(route, InvocationCompletionRoute::TailcallOrError { code });
            assert!(!route.normal_possible());
            assert_eq!(route.alternatives()[0].immediate_code(), Some(code));
            assert!(
                route.alternatives()[0]
                    .through_procedure_boundary_in(Some(dialect))
                    .normal_possible()
            );
            assert!(
                !route.alternatives()[1]
                    .through_procedure_boundary_in(Some(dialect))
                    .normal_possible()
            );
            assert_eq!(
                registry.invocation_completion_route_in_frame(
                    "tailcall",
                    args,
                    None,
                    VariableAliasFrame::Global
                ),
                Some(InvocationCompletionRoute::Tcl(CompletionCode::Error))
            );
            let route = registry
                .invocation_completion_route_in_frame(
                    "tailcall",
                    InvocationArguments::literals(&[]).with_dialect(dialect),
                    None,
                    VariableAliasFrame::Procedure,
                )
                .unwrap();
            assert_eq!(route.normal_possible(), empty);
        }
    }

    #[test]
    fn return_routes_retain_levels_and_legacy_grammar() {
        super::super::install_surfaces();
        for release in tcl_dialect::TclVersion::ALL {
            let dialect = InvocationDialect::for_version(release);
            let pending = route(&["-code", "return", "value"], dialect);
            assert_eq!(
                pending,
                InvocationCompletionRoute::Return(ReturnCompletionRoute {
                    eventual_code: CompletionCode::Ok,
                    remaining_level: 2,
                })
            );
            assert!(
                !pending
                    .through_procedure_boundary_in(Some(dialect))
                    .normal_possible()
            );
            assert!(
                pending
                    .through_procedure_boundary_in(Some(dialect))
                    .through_procedure_boundary_in(Some(dialect))
                    .normal_possible()
            );
            let modern = release >= tcl_dialect::TclVersion::V8_5;
            assert_eq!(
                route(&["-level", "0", "value"], dialect),
                InvocationCompletionRoute::Tcl(if modern {
                    CompletionCode::Ok
                } else {
                    CompletionCode::Error
                })
            );
            assert_eq!(
                route(&["-foo", "bar", "value"], dialect).immediate_code(),
                Some(if modern {
                    CompletionCode::Return
                } else {
                    CompletionCode::Error
                })
            );
        }
    }

    /// tclsh 8.4 has no `-level` (bad option), 8.5, 8.6 and 9.0 raise
    /// `bad -level value: expected non-negative integer but got "-1"`; every
    /// release completes with an error.
    #[test]
    fn a_negative_return_level_completes_with_an_error() {
        super::super::install_surfaces();
        for release in tcl_dialect::TclVersion::ALL {
            let dialect = InvocationDialect::for_version(release);
            assert_eq!(
                route(&["-level", "-1", "payload"], dialect),
                InvocationCompletionRoute::Tcl(CompletionCode::Error),
                "{release:?}"
            );
            assert_eq!(
                CommandRegistry::build_default().invocation_completion_knowledge(
                    "return",
                    InvocationArguments::literals(&["-level", "-1", "payload"])
                        .with_dialect(dialect),
                    dialect.authoring_query(),
                ),
                Some(
                    tcl_registry::registry::InvocationCompletionKnowledge::Exact(
                        tcl_registry::registry::ExactInvocationCompletion::Tcl(
                            CompletionCode::Error
                        )
                    )
                ),
                "knowledge {release:?}"
            );
        }
    }

    #[test]
    fn jim_keeps_return_code_until_its_procedure_boundary() {
        super::super::install_surfaces();
        let dialect = InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_84,
        ));
        for level in ["0", "1", "2"] {
            let pending = route(&["-code", "return", "-level", level, "value"], dialect);
            assert_eq!(
                pending,
                InvocationCompletionRoute::Return(ReturnCompletionRoute {
                    eventual_code: CompletionCode::Return,
                    remaining_level: level.parse().unwrap(),
                })
            );
        }
        assert_eq!(
            route(&["-foo", "bar", "value"], dialect),
            InvocationCompletionRoute::Tcl(CompletionCode::Error)
        );
        let pending = route(&["-code", "return", "-level", "0", "value"], dialect);
        assert_eq!(
            pending.through_procedure_boundary_in(Some(dialect)),
            InvocationCompletionRoute::Return(ReturnCompletionRoute {
                eventual_code: CompletionCode::Ok,
                remaining_level: 0,
            })
        );
        assert!(
            pending
                .through_procedure_boundary_in(Some(dialect))
                .through_procedure_boundary_in(Some(dialect))
                .normal_possible()
        );
    }

    #[test]
    fn dynamic_level_or_option_names_preserve_normal_continuation() {
        super::super::install_surfaces();
        use tcl_registry::InvocationWord::{Dynamic, Literal};
        let registry = CommandRegistry::build_default();
        let dialect = InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
        for words in [
            vec![Literal("-level"), Dynamic, Literal("payload")],
            vec![
                Literal("-code"),
                Dynamic,
                Dynamic,
                Literal("0"),
                Literal("payload"),
            ],
        ] {
            let route = registry
                .invocation_completion_route(
                    "return",
                    InvocationArguments::structured(&words).with_dialect(dialect),
                    dialect.authoring_query(),
                )
                .unwrap();
            assert!(
                route.normal_possible(),
                "dynamic options may select level zero: {words:?}"
            );
        }
        let words = [Literal("-code"), Dynamic, Literal("payload")];
        assert_eq!(
            registry.invocation_completion_route(
                "return",
                InvocationArguments::structured(&words).with_dialect(dialect),
                dialect.authoring_query()
            ),
            Some(InvocationCompletionRoute::ReturnOrError)
        );
    }
}

#[cfg(test)]
mod numeric_tests {
    use tcl_native_model::InvocationDialect;
    use tcl_registry::CompletionCode;
    use tcl_registry::completion_route::*;
    use tcl_registry::{CommandRegistry, InvocationArguments};

    #[test]
    fn native_completion_code_conversion_keeps_release_and_engine_differences() {
        super::super::install_surfaces();
        let registry = CommandRegistry::build_default();
        for release in tcl_dialect::TclVersion::ALL {
            let dialect = InvocationDialect::for_version(release);
            let words = ["-code", "-2147483649", "payload"];
            let route = registry
                .invocation_completion_route(
                    "return",
                    InvocationArguments::literals(&words).with_dialect(dialect),
                    dialect.authoring_query(),
                )
                .unwrap();
            let expected = if release < tcl_dialect::TclVersion::V9_0 {
                InvocationCompletionRoute::Return(ReturnCompletionRoute {
                    eventual_code: CompletionCode::Other(i32::MAX),
                    remaining_level: 1,
                })
            } else {
                InvocationCompletionRoute::Tcl(CompletionCode::Error)
            };
            assert_eq!(route, expected, "{release:?}");
        }
        let dialect = InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_84,
        ));
        let words = ["-code", "4294967296", "payload"];
        assert_eq!(
            registry.invocation_completion_route(
                "return",
                InvocationArguments::literals(&words).with_dialect(dialect),
                dialect.authoring_query()
            ),
            Some(InvocationCompletionRoute::Return(ReturnCompletionRoute {
                eventual_code: CompletionCode::Ok,
                remaining_level: 1
            }))
        );
        let words = ["-code", "signal", "payload"];
        assert_eq!(
            registry.invocation_completion_route(
                "return",
                InvocationArguments::literals(&words).with_dialect(dialect),
                dialect.authoring_query()
            ),
            Some(InvocationCompletionRoute::Return(ReturnCompletionRoute {
                eventual_code: CompletionCode::Other(5),
                remaining_level: 1
            }))
        );
    }
    #[test]
    fn jim_static_definition_retains_normal_completion_under_contextual_arity() {
        super::super::install_surfaces();
        let context = tcl_registry::model::ingress::static_context_for("jim");
        let registry = context.commands();
        let dialect = tcl_native_model::InvocationDialect::of_profile(
            tcl_registry::model::ingress::resolve_environment("jim").unit_profile(),
        );
        let args = tcl_registry::InvocationArguments::literals(&["p", "", "{x OLD}", "return $x"])
            .with_dialect(dialect);
        let route = registry
            .invocation_completion_route("proc", args, None)
            .unwrap();
        assert!(route.normal_possible(), "{route:?}");
    }
}
