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

//! Moved from `tcl-compiler/src/command_binding/substitution_template.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

#[test]
fn native_template_reads_keep_observer_updates_and_partial_parse_effects() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let context = tcl_registry::model::ingress::static_context_for(profile);
        for (source, expected) in [
            (
                r"set x 7; proc Read args {set ::x 8}; trace add variable x read Read; set value [subst -nocommands {return $x}]; list $value",
                "return 8",
            ),
            (
                r#"set x 7; set reads 0; proc Read args {incr ::reads}; trace add variable x read Read; set template "\$x \${bad"; catch {subst -nocommands $template}; list $reads"#,
                "1",
            ),
            (
                r"set x 7; set reads 0; proc Read args {incr ::reads; error BOOM}; trace add variable x read Read; catch {subst -nocommands {return $x}}; list $reads",
                "1",
            ),
            (r"set x 7; set value [subst {v=$x}]; list $value", "v=7"),
            (
                r"set x 7; set value [subst -nocommands {v=$x}]; list $value",
                "v=7",
            ),
            (
                r"set x 7; proc Read args {set ::x 8}; trace add variable x read Read; set value [subst {return $x}]; list $value",
                "return 8",
            ),
        ] {
            let bindings = SourceCommandBindings::analyse(
                source,
                tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
                context.commands().facts(),
            );
            let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
            let binding = bindings.invocation_at_source("list", at);
            assert_eq!(
                binding.evaluated_argument_values,
                [Some(expected.to_owned())].into(),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn a_command_part_leaves_the_template_walk_opaque() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0"] {
        let context = tcl_registry::model::ingress::static_context_for(profile);
        let source = r"set x 7; set value [subst {v=[set x]}]; list $value";
        let bindings = SourceCommandBindings::analyse(
            source,
            tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
            context.commands().facts(),
        );
        let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
        assert!(
            bindings.invocation_at_source("list", at).unknown,
            "{profile}"
        );
    }
}

#[test]
fn jim_template_scalar_acceptance_keeps_written_words_strict() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("jim");
    let source =
        r#"set x 7; set template "\${x"; set value [subst -nocommands $template]; list $value"#;
    let bindings = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
        context.commands().facts(),
    );
    let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
    assert_eq!(
        bindings
            .invocation_at_source("list", at)
            .evaluated_argument_values,
        [Some("7".into())].into()
    );
    let source = r#"set template "\$[1+2]"; set value [subst -nocommands $template]; list $value"#;
    let bindings = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
        context.commands().facts(),
    );
    let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
    assert!(bindings.invocation_at_source("list", at).unknown);
}

#[test]
fn jim_template_escaping_and_free_text_names_use_native_policy() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context = tcl_registry::model::ingress::static_context_for(profile);
        let source = r"set x 7; set template {\$x}; set value [subst -nocommands -nobackslashes $template]; list $value";
        let bindings = SourceCommandBindings::analyse(
            source,
            tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
            context.commands().facts(),
        );
        let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
        let expected = if profile == "jim" { r"\$x" } else { r"\7" };
        assert_eq!(
            bindings
                .invocation_at_source("list", at)
                .evaluated_argument_values,
            [Some(expected.into())].into(),
            "{profile}"
        );
    }
    let context = tcl_registry::model::ingress::static_context_for("jim");
    let source = r#"set {x y} 8; set template "\${x y"; set value [subst -nocommands $template]; list $value"#;
    let bindings = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
        context.commands().facts(),
    );
    let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
    assert_eq!(
        bindings
            .invocation_at_source("list", at)
            .evaluated_argument_values,
        [Some("8".into())].into()
    );
    let source = r#"set a [list b VALUE]; set template "\${a(b)"; set value [subst -nocommands $template]; list $value"#;
    let bindings = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
        context.commands().facts(),
    );
    let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
    assert!(bindings.invocation_at_source("list", at).unknown);
}

#[test]
fn native_template_flags_and_scalar_values_are_frozen_without_object_proof() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context = tcl_registry::model::ingress::static_context_for(profile);
        for (flags, expected) in [
            ("-nocommands -nobackslashes", r"return 7\n"),
            ("-nocommands -novariables -nobackslashes", r"return $x\n"),
        ] {
            let source =
                format!(r"set x 7; set value [subst {flags} {{return $x\n}}]; list $value");
            let bindings = SourceCommandBindings::analyse(
                &source,
                tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
                context.commands().facts(),
            );
            let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
            let binding = bindings.invocation_at_source("list", at);
            assert_eq!(
                binding.evaluated_argument_values,
                [Some(expected.to_owned())].into(),
                "{profile}: {source}"
            );
            let place = tcl_compiler::var_resolve::resolve_literal_place(
                "value",
                &binding.variable_context,
                false,
                context.commands().facts(),
            );
            assert!(
                binding
                    .variable_context
                    .contents_native_numeric_at(&place, context.commands().facts())
                    .is_none()
            );
        }
    }
}

#[test]
fn array_index_commands_and_unknown_templates_retain_their_effect_residual() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for source in [
        "set k OLD; array set a {z VALUE}; subst -nocommands {$a([set k z])}; list $k",
        "subst -nocommands $unknown; list DONE",
    ] {
        let bindings = SourceCommandBindings::analyse(
            source,
            tcl_lexer::LexerConfig::default(),
            registry.facts(),
        );
        let at = u32::try_from(source.rfind("list ").unwrap()).unwrap();
        assert!(
            bindings.invocation_at_source("list", at).unknown,
            "{source}"
        );
    }
}
