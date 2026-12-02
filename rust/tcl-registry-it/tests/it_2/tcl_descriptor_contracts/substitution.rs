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

use tcl_registry::substitution::SubstitutionKinds;

#[test]
fn native_runtime_option_declaration_matches_registry_surface_and_family_fold() {
    crate::install_surfaces();
    // Native proof: naming.substitution.original-options-and-flag-families
    // docs/design/analysis/name-resolution-proofs/substitution-original-options-and-flag-families.md
    use tcl_registry::substitution::{
        NativeSubstitutionOptions, SubstitutionOptionError,
        SubstitutionTemplateSelection as Selection,
    };
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context = tcl_registry::model::ingress::static_context_for(engine);
        let dialect =
            tcl_native_model::InvocationDialect::of_profile(context.commands().profile().unwrap());
        let options = NativeSubstitutionOptions::select(dialect).unwrap();
        assert_eq!(options.kinds(&[]), Ok(SubstitutionKinds::ALL));
        assert_eq!(
            options.kinds(&[options.names().len()]),
            Err(SubstitutionOptionError::UnknownOption)
        );
        let words = [
            tcl_registry::InvocationWord::Literal("-variables"),
            tcl_registry::InvocationWord::Literal("$x"),
        ];
        let invocation = tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("subst"),
            &words,
        )
        .with_dialect(dialect);
        let resolved = context
            .commands()
            .resolve_structured_invocation(invocation, dialect.authoring_query())
            .resolved()
            .unwrap();
        let declared = resolved
            .semantics
            .options
            .available()
            .map(|option| option.name)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            declared,
            options.names().iter().copied().collect(),
            "{engine}"
        );
        let selected = resolved.native_substitution_template();
        if engine == "tcl9.1" {
            assert_eq!(
                options.names()[..3],
                ["-backslashes", "-commands", "-variables"]
            );
            assert_eq!(
                options.kinds(&[2]),
                Ok(SubstitutionKinds {
                    variables: true,
                    ..SubstitutionKinds::NONE
                })
            );
            assert_eq!(
                options.kinds(&[2, 4]),
                Err(SubstitutionOptionError::MixedFamilies)
            );
            assert!(matches!(
                selected,
                Selection::Template {
                    kinds: SubstitutionKinds {
                        backslashes: false,
                        commands: false,
                        variables: true
                    },
                    ..
                }
            ));
        } else {
            assert_eq!(selected, Selection::InvalidArguments, "{engine}");
        }
    }
}

#[test]
fn native_template_selection_retains_flags_availability_and_unknown_operands() {
    crate::install_surfaces();
    use tcl_registry::substitution::SubstitutionTemplateSelection as Selection;
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context = tcl_registry::model::ingress::static_context_for(profile);
        let dialect =
            tcl_native_model::InvocationDialect::of_profile(context.commands().profile().unwrap());
        let words = [
            tcl_registry::InvocationWord::Literal("-noc"),
            tcl_registry::InvocationWord::Dynamic,
        ];
        let invocation = tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("subst"),
            &words,
        )
        .with_dialect(dialect);
        let resolved = context
            .commands()
            .resolve_structured_invocation(invocation, dialect.authoring_query())
            .resolved()
            .unwrap();
        assert!(
            matches!(
                resolved.native_substitution_template(),
                Selection::Template {
                    template_at: 1,
                    kinds: SubstitutionKinds {
                        commands: false,
                        backslashes: true,
                        variables: true
                    },
                    ..
                }
            ),
            "{profile}"
        );
        let words = [
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Literal("$x"),
        ];
        let invocation = tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("subst"),
            &words,
        )
        .with_dialect(dialect);
        let resolved = context
            .commands()
            .resolve_structured_invocation(invocation, dialect.authoring_query())
            .resolved()
            .unwrap();
        assert_eq!(resolved.native_substitution_template(), Selection::Unknown);
    }
}

fn assert_substituted_template_declines(
    spec: &tcl_registry::native_compilation::NativeCompilationSpec,
    invocation: tcl_registry::InvocationWords<'_>,
    dialect: tcl_native_model::InvocationDialect,
    entry: tcl_registry::native_compilation::NativeCompilationContext,
    profile: &str,
) {
    use tcl_registry::native_compilation::{
        NativeCompilationSelection as Selection, NativeCompilationWordShape as Shape,
    };
    for shape in [Shape::Substituted, Shape::BackslashLiteral] {
        assert_eq!(
            spec.select(invocation, &[Shape::Literal, shape], Some(dialect), entry),
            Selection::Generic,
            "{profile}: {shape:?}"
        );
    }
}

#[test]
fn native_template_compiler_requires_original_simple_operand() {
    crate::install_surfaces();
    use tcl_registry::native_compilation::{
        NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
        NativeCompilationSelection as Selection, NativeCompilationWordShape as Shape,
    };
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context = tcl_registry::model::ingress::static_context_for(profile);
        let dialect =
            tcl_native_model::InvocationDialect::of_profile(context.commands().profile().unwrap());
        let spec = context
            .commands()
            .get_for_surface("subst", dialect.authoring_query())
            .unwrap()
            .native_compilation
            .unwrap();
        let words = [
            tcl_registry::InvocationWord::Literal("-nocommands"),
            tcl_registry::InvocationWord::Literal("$x ${bad"),
        ];
        let invocation = tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("subst"),
            &words,
        )
        .with_dialect(dialect);
        let entry = NativeCompilationContext {
            mode: NativeCompilationMode::BytecodeObject,
            frame: NativeCompilationFrame::ScriptCode,
            ..Default::default()
        };
        assert_substituted_template_declines(&spec, invocation, dialect, entry, profile);
        if spec.compiler_hook_presence(dialect) == Some(true) {
            let scalar = [
                tcl_registry::InvocationWord::Literal("-noc"),
                tcl_registry::InvocationWord::Literal("return $x"),
            ];
            let scalar = tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("subst"),
                &scalar,
            )
            .with_dialect(dialect);
            assert!(matches!(
                spec.select(
                    scalar,
                    &[Shape::Literal, Shape::BracedLiteral],
                    Some(dialect),
                    entry
                ),
                Selection::Inline { .. }
            ));
            assert_eq!(
                spec.select(
                    scalar,
                    &[Shape::Substituted, Shape::BracedLiteral],
                    Some(dialect),
                    entry
                ),
                Selection::Generic
            );
            let array = [
                tcl_registry::InvocationWord::Literal("-nocommands"),
                tcl_registry::InvocationWord::Literal("$a([side])"),
            ];
            let array = tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("subst"),
                &array,
            )
            .with_dialect(dialect);
            // An array index still runs its command under -nocommands.
            assert!(matches!(
                spec.select(
                    array,
                    &[Shape::Literal, Shape::BracedLiteral],
                    Some(dialect),
                    entry
                ),
                Selection::Inline { .. }
            ));

            assert_eq!(
                spec.select(
                    invocation,
                    &[Shape::Literal, Shape::BracedLiteral],
                    Some(dialect),
                    entry
                ),
                Selection::Unknown,
                "accepted template compiler traversal remains separate"
            );
            assert_eq!(
                spec.select(
                    invocation,
                    &[Shape::Literal, Shape::Opaque],
                    Some(dialect),
                    entry
                ),
                Selection::Unknown,
                "missing original shape cannot prove compiler decline"
            );
        }
    }
}
