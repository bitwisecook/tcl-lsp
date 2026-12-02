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

//! Script timing of arguments and options, callback scripts and callback taint inputs.

use tcl_registry::{ArgRole, CommandSpec, Traits, registry::CommandRegistry};

fn callback_metadata_registry() -> CommandRegistry {
    let mut registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl9.1").unwrap());
    for (package, version) in [("Tk", "9.1"), ("tcltest", "2.5.8"), ("bibtex", "0.8")] {
        registry.insert_ambient_package(package, version);
    }
    registry
}

#[test]
fn script_timing_is_exact_for_mixed_immediate_and_deferred_arguments() {
    super::install_surfaces();
    use tcl_registry::hover::{OptionSpec, OptionValue, ScriptTiming};

    static OPTIONS: &[OptionSpec] = &[OptionSpec {
        name: "-later",
        value: OptionValue::deferred_script(),
        detail: "stored callback",
        ..OptionSpec::DEFAULT
    }];
    let mut reg = CommandRegistry::build_default();
    reg.insert(CommandSpec {
        name: "mixed-script-timing",
        arity: tcl_registry::Arity::exact(3),
        arg_roles: &[(0, ArgRole::Body)],
        options: OPTIONS,
        ..CommandSpec::DEFAULT
    });

    let args = ["{error now}", "-later", "{error later}"];
    assert_eq!(
        reg.script_timing("mixed-script-timing", &args, 0, None),
        Some(ScriptTiming::SameInvocation),
    );
    assert_eq!(
        reg.script_timing("mixed-script-timing", &args, 2, None),
        Some(ScriptTiming::Deferred),
    );
    assert_eq!(
        reg.script_timing("mixed-script-timing", &args, 1, None),
        None,
    );
}

#[test]
fn typed_callback_inputs_do_not_override_argument_sensitive_timing() {
    super::install_surfaces();
    use tcl_registry::hover::ScriptTiming;
    use tcl_registry::{CallbackTaintInput, InvocationWord, InvocationWords};
    let mut registry = CommandRegistry::build_default();
    registry.insert(CommandSpec {
        name: "timed-callback",
        arity: tcl_registry::Arity::exact(2),
        arg_roles: &[(1, ArgRole::Body)],
        traits: Traits::DEFERS_BODY,
        callback_taint_inputs: &[(1, &[CallbackTaintInput::TK_EVENT_CHAR])],
        script_timing_resolver: Some(|_| vec![(1, ScriptTiming::SameInvocation)]),
        ..CommandSpec::DEFAULT
    });
    let unknown = [InvocationWord::Dynamic, InvocationWord::Literal("eval %A")];
    assert_eq!(
        registry.callback_taint_inputs_words(
            InvocationWords::structured(InvocationWord::Literal("timed-callback"), &unknown),
            1,
            None,
        ),
        &[] as &[CallbackTaintInput]
    );
    let known = [
        InvocationWord::Literal("window"),
        InvocationWord::Literal("eval %A"),
    ];
    assert_eq!(
        registry.callback_taint_inputs_words(
            InvocationWords::structured(InvocationWord::Literal("timed-callback"), &known),
            1,
            None,
        ),
        &[] as &[CallbackTaintInput]
    );
}

#[test]
fn legacy_trace_prefix_timing_requires_a_release_with_that_form() {
    super::install_surfaces();
    use tcl_registry::hover::ScriptTiming;
    for (profile, available) in [
        ("tcl8.4", true),
        ("tcl8.5", true),
        ("tcl8.6", true),
        ("tcl9.0", false),
        ("tcl9.1", false),
    ] {
        let owner = tcl_registry::model::ingress::static_context_for(profile);
        let registry = owner.commands();
        for (operation, timing) in [
            ("variable", ScriptTiming::Deferred),
            ("vdelete", ScriptTiming::ReferenceOnly),
        ] {
            assert_eq!(
                registry.script_timing("trace", &[operation, "v", "w", "handler"], 3, None),
                available.then_some(timing),
                "{profile}: {operation}"
            );
        }
    }
}

#[test]
fn option_timing_resolver_overrides_static_default_for_bibtex_input_mode() {
    super::install_surfaces();
    use tcl_registry::hover::ScriptTiming;

    let reg = callback_metadata_registry();
    let in_memory = ["-recordcommand", "record", "@book{x}"];
    assert_eq!(
        reg.script_timing("bibtex::parse", &in_memory, 1, None),
        Some(ScriptTiming::SameInvocation),
    );

    let channel = ["-recordcommand", "record", "-channel", "input"];
    assert_eq!(
        reg.script_timing("bibtex::parse", &channel, 1, None),
        Some(ScriptTiming::Deferred),
    );

    let completion = ["-command", "done", "-channel", "input"];
    assert_eq!(
        reg.script_timing("bibtex::parse", &completion, 1, None),
        Some(ScriptTiming::Deferred),
    );
}
