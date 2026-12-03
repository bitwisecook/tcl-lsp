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

use tcl_dialect::{DialectProfile, model::SurfaceLayer};
use tcl_registry::{AppendedArity, ArgRole, CommandRegistry, Traits};

fn callback_metadata_registry() -> CommandRegistry {
    let mut registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl9.1").unwrap());
    for (package, version) in [("Tk", "9.1"), ("tcltest", "2.5.8"), ("bibtex", "0.8")] {
        registry.insert_ambient_package(package, version);
    }
    registry
}

#[test]
fn shipped_script_options_distinguish_tk_callbacks_from_tcltest_bodies() {
    use tcl_registry::hover::ScriptTiming;
    crate::install_surfaces();

    let reg = callback_metadata_registry();
    let button = [".b", "-command", "{return}"];
    assert_eq!(
        reg.script_timing("button", &button, 2, None),
        Some(ScriptTiming::Deferred),
    );

    let test = ["sample", "description", "-body", "{error failure}"];
    assert_eq!(
        reg.script_timing("tcltest::test", &test, 3, None),
        Some(ScriptTiming::SameInvocation),
    );

    let dump = ["dump", "-command", "visit", "1.0"];
    assert_eq!(
        reg.instance_script_timing("text", ".receiver", &dump, 2, None),
        Some(ScriptTiming::SameInvocation),
        "text dump calls its prefix synchronously for each returned item"
    );
    let sync = ["sync", "-command", "ready"];
    assert_eq!(
        reg.instance_script_timing("text", ".receiver", &sync, 2, None),
        Some(ScriptTiming::Deferred),
        "text sync schedules its prefix after metrics become current"
    );
}

#[test]
fn callback_taint_inputs_are_exact_and_exclude_tk_bookkeeping() {
    use tcl_registry::CallbackTaintInput;
    crate::install_surfaces();

    let reg = callback_metadata_registry();
    let validation = [".entry", "-validatecommand", "{eval %P}"];
    assert_eq!(
        reg.callback_taint_inputs("entry", &validation, 2, None),
        &[
            CallbackTaintInput::TK_PROPOSED_VALUE,
            CallbackTaintInput::TK_CURRENT_VALUE,
            CallbackTaintInput::TK_EDIT_TEXT,
        ],
    );
    let bind = [".entry", "<Key>", "{eval %A}"];
    assert_eq!(
        reg.callback_taint_inputs("bind", &bind, 2, None),
        &[CallbackTaintInput::TK_EVENT_CHAR],
    );
    let plain_command = [".entry", "-command", "{eval %P}"];
    assert!(
        reg.callback_taint_inputs("button", &plain_command, 2, None)
            .is_empty(),
        "a deferred callback without user substitutions must stay clean"
    );

    let canvas_bind = ["bi", "item", "<Key>", "{eval %A}"];
    assert_eq!(
        reg.instance_callback_taint_inputs("canvas", ".canvas", &canvas_bind, 3, None),
        &[CallbackTaintInput::TK_EVENT_CHAR],
        "a unique-prefix widget subcommand must select its callback table"
    );

    let abbreviated_configure = ["conf", "-validatecommand", "{eval %P}"];
    assert_eq!(
        reg.instance_callback_taint_inputs("entry", ".entry", &abbreviated_configure, 2, None,),
        &[
            CallbackTaintInput::TK_PROPOSED_VALUE,
            CallbackTaintInput::TK_CURRENT_VALUE,
            CallbackTaintInput::TK_EDIT_TEXT,
        ],
        "a unique-prefix widget method must inherit constructor callback options"
    );

    let instance_bind = ["bind", "all", "<Key>", "{eval %A}"];
    assert_eq!(
        reg.instance_callback_taint_inputs("canvas", ".canvas", &instance_bind, 3, None,),
        &[CallbackTaintInput::TK_EVENT_CHAR],
        "a positional instance-method callback must use its method table"
    );
    assert!(
        reg.instance_callback_taint_inputs(
            "entry",
            ".entry",
            &["configure", "-validatecommand"],
            1,
            None,
        )
        .is_empty(),
        "the option word itself is not callback text"
    );
}

#[test]
fn classic_entry_callback_synonyms_and_spinbox_command_carry_user_text() {
    use tcl_registry::CallbackTaintInput;
    crate::install_surfaces();

    let validation = [
        CallbackTaintInput::TK_PROPOSED_VALUE,
        CallbackTaintInput::TK_CURRENT_VALUE,
        CallbackTaintInput::TK_EDIT_TEXT,
    ];
    for (tcl, tk) in [
        ("tcl8.4", "8.4"),
        ("tcl8.5", "8.5"),
        ("tcl8.6", "8.6"),
        ("tcl9.0", "9.0"),
        ("tcl9.1", "9.1"),
    ] {
        let mut reg = CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find(tcl).unwrap());
        reg.insert_ambient_package("Tk", tk);
        for command in ["entry", "spinbox"] {
            for option in ["-vcmd", "-invcmd"] {
                let words = [".w", option, "{eval %P}"];
                assert_eq!(
                    reg.callback_taint_inputs(command, &words, 2, None),
                    &validation,
                    "Tk {tk} {command} {option} is a synonym of a validation callback"
                );
                let method = ["configure", option, "{eval %P}"];
                assert_eq!(
                    reg.instance_callback_taint_inputs(command, ".w", &method, 2, None),
                    &validation,
                    "Tk {tk} {command} configure {option}"
                );
            }
        }
        let command = [".w", "-command", "{eval %s}"];
        assert_eq!(
            reg.callback_taint_inputs("spinbox", &command, 2, None),
            &[CallbackTaintInput::TK_CURRENT_VALUE],
            "Tk {tk} spinbox -command receives the editable text as %s"
        );
        assert!(
            reg.callback_taint_inputs("ttk::spinbox", &command, 2, None)
                .is_empty(),
            "Tk {tk} ttk::spinbox runs -command with `uplevel #0`, no % substitution"
        );
    }
}

#[test]
fn callback_scripts_are_the_deferred_words_of_a_command_that_stores_no_definition() {
    crate::install_surfaces();
    let reg = CommandRegistry::build_default();
    let callbacks: &[(&str, &[&str], &[usize])] = &[
        ("after", &["100", "{set done 1}"], &[1]),
        ("after", &["idle", "{set done 1}"], &[1]),
        (
            "trace",
            &["add", "variable", "x", "write", "{set go 0 ;#}"],
            &[4],
        ),
        ("bind", &[".", "<Key>", "{set go 0}"], &[2]),
        ("fileevent", &["stdin", "readable", "{set go 0}"], &[2]),
        ("chan", &["event", "stdin", "readable", "{set go 0}"], &[3]),
        ("interp", &["bgerror", "{}", "{set go 0 ;#}"], &[2]),
        ("button", &[".b", "-command", "{set go 0}"], &[2]),
    ];
    for (name, args, expected) in callbacks {
        assert_eq!(
            reg.callback_script_indices(name, args, None),
            *expected,
            "{name} {args:?}"
        );
    }
    // A definition's body is dormant and runs in a frame of its own, and
    // the scripts these run now or only name are no callback.
    let none: &[(&str, &[&str])] = &[
        ("proc", &["p", "{}", "{set x 1}"]),
        ("snit::method", &["T", "m", "{}", "{set x 1}"]),
        ("lambda", &["{}", "{set x 1}"]),
        ("catch", &["{set x 1}"]),
        ("if", &["1", "{set x 1}"]),
        ("uplevel", &["#0", "{set x 1}"]),
        ("trace", &["remove", "variable", "x", "write", "cb"]),
        ("set", &["x", "1"]),
    ];
    for (name, args) in none {
        assert!(
            reg.callback_script_indices(name, args, None).is_empty(),
            "{name} {args:?}"
        );
    }
}

#[test]
fn typed_callback_inputs_preserve_unknown_prefix_slots_and_decline_expansion() {
    use tcl_registry::{CallbackTaintInput, InvocationWord, InvocationWords};
    crate::install_surfaces();
    let registry = callback_metadata_registry();
    let unknown_window = [
        InvocationWord::Dynamic,
        InvocationWord::Literal("<Key>"),
        InvocationWord::Literal("eval %A"),
    ];
    let invocation = InvocationWords::structured(InvocationWord::Literal("bind"), &unknown_window);
    assert_eq!(
        registry.callback_taint_inputs_words(invocation, 2, None),
        &[CallbackTaintInput::TK_EVENT_CHAR]
    );
    assert_eq!(
        registry.callback_taint_inputs_words(invocation, 1, None),
        &[] as &[CallbackTaintInput]
    );
    for arguments in [&unknown_window[..1], &unknown_window[..2]] {
        assert_eq!(
            registry.callback_taint_inputs_words(
                InvocationWords::structured(InvocationWord::Literal("bind"), arguments),
                2,
                None,
            ),
            &[] as &[CallbackTaintInput]
        );
    }
    let invalid = [
        InvocationWord::Dynamic,
        InvocationWord::Literal("<Key>"),
        InvocationWord::Literal("eval %A"),
        InvocationWord::Literal("extra"),
    ];
    assert_eq!(
        registry.callback_taint_inputs_words(
            InvocationWords::structured(InvocationWord::Literal("bind"), &invalid),
            2,
            None,
        ),
        &[] as &[CallbackTaintInput]
    );
    let canvas = [
        InvocationWord::Literal("bind"),
        InvocationWord::Dynamic,
        InvocationWord::Literal("<Key>"),
        InvocationWord::Literal("eval %A"),
    ];
    assert_eq!(
        registry.instance_callback_taint_inputs_words(
            "canvas",
            InvocationWords::structured(InvocationWord::Literal(".canvas"), &canvas),
            3,
            None,
        ),
        &[CallbackTaintInput::TK_EVENT_CHAR]
    );
    let expanded_window = [InvocationWord::Expanded, InvocationWord::Literal("eval %A")];
    assert_eq!(
        registry.callback_taint_inputs_words(
            InvocationWords::structured(InvocationWord::Literal("bind"), &expanded_window),
            1,
            None,
        ),
        &[] as &[CallbackTaintInput]
    );
    let unknown_option = [
        InvocationWord::Literal(".entry"),
        InvocationWord::Dynamic,
        InvocationWord::Literal("eval %P"),
    ];
    assert_eq!(
        registry.callback_taint_inputs_words(
            InvocationWords::structured(InvocationWord::Literal("entry"), &unknown_option),
            2,
            None,
        ),
        &[] as &[CallbackTaintInput]
    );
}

#[test]
fn argument_sensitive_timing_distinguishes_registration_and_send_forms() {
    use tcl_registry::hover::ScriptTiming;
    crate::install_surfaces();

    let reg = callback_metadata_registry();
    assert_eq!(
        reg.instance_script_timing(
            "canvas",
            ".receiver",
            &["bind", "tag", "<Button-1>", "clicked"],
            3,
            None,
        ),
        Some(ScriptTiming::Deferred),
    );
    assert_eq!(
        reg.instance_script_timing(
            "canvas",
            ".receiver",
            &["bi", "tag", "<Button-1>", "clicked"],
            3,
            None,
        ),
        Some(ScriptTiming::Deferred),
        "canvas bind's unique prefix must select the positional timing resolver",
    );
    assert_eq!(
        reg.script_timing(
            "wm",
            &["protocol", ".w", "WM_DELETE_WINDOW", "close"],
            3,
            None,
        ),
        Some(ScriptTiming::Deferred),
    );
    assert_eq!(
        reg.script_timing("wm", &["prot", ".w", "WM_DELETE_WINDOW", "close"], 3, None,),
        Some(ScriptTiming::Deferred),
        "wm protocol's unique prefix must not fall back to same-invocation timing",
    );
    assert_eq!(
        reg.script_timing("send", &["other", "work"], 1, None),
        Some(ScriptTiming::SameInvocation),
    );
    assert_eq!(
        reg.script_timing("send", &["-async", "other", "work"], 2, None,),
        Some(ScriptTiming::Deferred),
    );
    assert_eq!(
        reg.script_timing("send", &["-async", "other", "work", "argument"], 2, None,),
        None,
        "a concatenated multi-word script is not a fictional Body position",
    );
    assert_eq!(
        reg.script_timing(
            "selection",
            &["handle", "-type", "UTF8_STRING", ".w", "provide"],
            4,
            None,
        ),
        Some(ScriptTiming::Deferred),
    );
    assert_eq!(
        reg.script_timing(
            "selection",
            &["h", "-type", "UTF8_STRING", ".w", "provide"],
            4,
            None,
        ),
        Some(ScriptTiming::Deferred),
        "selection handle's unique prefix must select its positional timing resolver",
    );
    assert_eq!(
        reg.script_timing("selection", &["o", "-command", "lost", ".w"], 2, None,),
        Some(ScriptTiming::Deferred),
        "subcommand option timing must use the same unique-prefix resolution",
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn command_prefix_hosts_report_their_exact_phase() {
    use tcl_registry::hover::ScriptTiming;
    crate::install_surfaces();

    let reg = callback_metadata_registry();
    let cases: &[(&str, &[&str], usize, ScriptTiming)] = &[
        // Immediate consumers execute the prefix before returning.
        (
            "lsort",
            &["-command", "compare", "{b a}"],
            1,
            ScriptTiming::SameInvocation,
        ),
        (
            "coroprobe",
            &["worker", "inspect"],
            1,
            ScriptTiming::SameInvocation,
        ),
        (
            "generator",
            &["reduce", "combine", "0", "values"],
            1,
            ScriptTiming::SameInvocation,
        ),
        // Registration and asynchronous forms store the prefix.
        (
            "socket",
            &["-server", "accept", "0"],
            1,
            ScriptTiming::Deferred,
        ),
        (
            "fcopy",
            &["in", "out", "-command", "done"],
            3,
            ScriptTiming::Deferred,
        ),
        (
            "chan",
            &["copy", "in", "out", "-command", "done"],
            4,
            ScriptTiming::Deferred,
        ),
        (
            "interp",
            &["alias", "", "aliasName", "", "target"],
            4,
            ScriptTiming::Deferred,
        ),
        (
            "interp",
            &["bgerror", "", "handler"],
            2,
            ScriptTiming::Deferred,
        ),
        (
            "namespace",
            &["unknown", "handler"],
            1,
            ScriptTiming::Deferred,
        ),
        (
            "package",
            &["unknown", "handler"],
            1,
            ScriptTiming::Deferred,
        ),
        (
            "coroinject",
            &["worker", "handler"],
            1,
            ScriptTiming::Deferred,
        ),
        (
            "tcltest::customMatch",
            &["mode", "handler"],
            1,
            ScriptTiming::Deferred,
        ),
        (
            "trace",
            &["add", "variable", "v", "write", "handler"],
            4,
            ScriptTiming::Deferred,
        ),
        (
            "generator",
            &["map", "transform", "values"],
            1,
            ScriptTiming::Deferred,
        ),
        (
            "hook",
            &["bind", "subject", "name", "observer", "handler"],
            4,
            ScriptTiming::Deferred,
        ),
        (
            "comm::comm",
            &["send", "-command", "handler", "peer", "work"],
            2,
            ScriptTiming::Deferred,
        ),
        (
            "mime::getbody",
            &["token", "-command", "handler"],
            2,
            ScriptTiming::Deferred,
        ),
        (
            "stringprep::register",
            &["profile", "-prohibitedCommand", "handler"],
            2,
            ScriptTiming::Deferred,
        ),
        (
            "tcl::chan::halfpipe",
            &["-close-command", "handler"],
            1,
            ScriptTiming::Deferred,
        ),
        // Removal forms name executable text without running or storing it.
        (
            "trace",
            &["remove", "variable", "v", "write", "handler"],
            4,
            ScriptTiming::ReferenceOnly,
        ),
    ];

    for &(command, args, index, expected) in cases {
        assert_eq!(
            reg.script_timing(command, args, index, None),
            Some(expected),
            "wrong phase for {command} {args:?} argument {index}",
        );
    }

    assert_eq!(
        reg.script_timing("trace", &["a", "v", "v", "write", "handler"], 4, None,),
        Some(ScriptTiming::Deferred),
        "unique-prefix subcommands and trace types preserve phase metadata",
    );
}

#[test]
fn instance_timing_requires_the_selected_provider_and_method() {
    use tcl_registry::hover::ScriptTiming;
    crate::install_surfaces();

    let provided = callback_metadata_registry();
    let arguments = ["dump", "-command", "visit", "1.0"];
    assert_eq!(
        provided.instance_script_timing("text", ".receiver", &arguments, 2, None),
        Some(ScriptTiming::SameInvocation),
    );
    let unprovided = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl9.1").unwrap());
    assert_eq!(
        unprovided.instance_script_timing("text", ".receiver", &arguments, 2, None),
        None,
    );
    assert_eq!(
        provided.instance_script_timing("text", ".receiver", &["unknown", "visit"], 1, None),
        None,
    );
    assert_eq!(
        provided.instance_script_timing("text", ".receiver", &arguments, 1, None),
        None,
        "an option name is not executable callback text",
    );
}

#[test]
fn constructor_option_callbacks_keep_their_original_argument_positions() {
    use tcl_registry::hover::ScriptTiming;
    crate::install_surfaces();
    let registry = callback_metadata_registry();
    let constructor = [".canvas", "-xscrollcommand", "visit"];
    assert_eq!(
        registry.script_timing("canvas", &constructor, 2, None),
        Some(ScriptTiming::Deferred),
    );
    for index in [0, 1] {
        assert_eq!(
            registry.script_timing("canvas", &constructor, index, None),
            None
        );
    }
    assert_eq!(
        registry.script_timing("canvas", &[".canvas", "-xscrollcommand"], 2, None),
        None,
    );
    let method = ["configure", "-xscrollcommand", "visit"];
    assert_eq!(
        registry.instance_script_timing("canvas", ".canvas", &method, 2, None),
        Some(ScriptTiming::Deferred),
    );
    assert_eq!(
        registry.instance_script_timing("canvas", ".canvas", &method, 1, None),
        None,
    );
    for query in [vec!["configure"], vec!["configure", "-xscrollcommand"]] {
        let invocation = registry
            .resolve_instance_invocation("canvas", ".canvas", &query, None)
            .expect("the provided classic widget retains its configure query");
        assert!(!invocation.semantics.mutator);
        // It reads widget state no source evidence closes (issue #1712).
        assert!(!invocation.facts().is_pure());
        assert_eq!(
            registry.instance_script_timing("canvas", ".canvas", &query, 1, None),
            None,
            "query forms do not execute the stored option value",
        );
    }
    let setter = registry
        .resolve_instance_invocation("canvas", ".canvas", &method, None)
        .expect("the provided classic widget retains its configure setter");
    assert!(setter.semantics.mutator);
    assert!(
        setter
            .semantics
            .traits
            .contains(Traits::CONFIGURES_INSTANCE_OPTIONS)
    );
    let cget = ["cget", "-xscrollcommand"];
    let invocation = registry
        .resolve_instance_invocation("canvas", ".canvas", &cget, None)
        .expect("the provided classic widget retains its cget method");
    assert!(!invocation.semantics.mutator);
    assert_eq!(
        registry.instance_script_timing("canvas", ".canvas", &cget, 1, None),
        None,
    );
}

#[test]
fn known_stored_tk_command_prefixes_are_deferred() {
    use tcl_registry::hover::ScriptTiming;
    crate::install_surfaces();

    let reg = callback_metadata_registry();
    let stored = [
        ("canvas", "-xscrollcommand"),
        ("canvas", "-yscrollcommand"),
        ("entry", "-xscrollcommand"),
        ("listbox", "-xscrollcommand"),
        ("listbox", "-yscrollcommand"),
        ("menu", "-tearoffcommand"),
        ("scale", "-command"),
        ("scrollbar", "-command"),
        ("spinbox", "-xscrollcommand"),
        ("text", "-xscrollcommand"),
        ("text", "-yscrollcommand"),
        ("ttk::combobox", "-xscrollcommand"),
        ("ttk::entry", "-xscrollcommand"),
        ("ttk::scale", "-command"),
        ("ttk::scrollbar", "-command"),
        ("ttk::spinbox", "-xscrollcommand"),
        ("ttk::treeview", "-xscrollcommand"),
        ("ttk::treeview", "-yscrollcommand"),
        ("tk_chooseDirectory", "-command"),
        ("tk_getOpenFile", "-command"),
        ("tk_getSaveFile", "-command"),
        ("tk_messageBox", "-command"),
    ];
    for (command, option) in stored {
        let spec = reg
            .get_for_surface(command, reg.own_surface_query())
            .unwrap();
        let arguments = if spec.constructor_prefix_words().is_some() {
            vec![".w", option, "callback"]
        } else {
            vec![option, "callback"]
        };
        assert_eq!(
            reg.script_timing(command, &arguments, arguments.len() - 1, None),
            Some(ScriptTiming::Deferred),
            "{command} {option} stores its command prefix",
        );
    }

    assert_eq!(
        reg.instance_script_timing(
            "text",
            ".receiver",
            &["dump", "-command", "visit", "1.0"],
            2,
            None,
        ),
        Some(ScriptTiming::SameInvocation),
    );
    assert_eq!(
        reg.instance_script_timing(
            "ttk::treeview",
            ".receiver",
            &["sort", "root", "-command", "compare"],
            3,
            None,
        ),
        Some(ScriptTiming::SameInvocation),
    );
}

#[test]
fn ttk_widgets_require_tk_8_5() {
    crate::install_surfaces();
    // ttk (themed Tk) widgets were introduced in Tk 8.5, so they must be
    // gated out when only an older Tk is guaranteed by `package require`.
    let reg = CommandRegistry::build_default();
    for name in [
        "ttk::button",
        "ttk::treeview",
        "ttk::notebook",
        "ttk::style",
    ] {
        let spec = reg.get(name).unwrap_or_else(|| panic!("{name} registered"));
        assert!(
            !spec.available_for_version(Some("8.4")),
            "{name} must not be available under Tk 8.4",
        );
        assert!(
            spec.available_for_version(Some("8.5")),
            "{name} must be available under Tk 8.5",
        );
        assert!(
            spec.available_for_version(None),
            "{name} must be permissive when no Tk version is pinned",
        );
    }
}

#[test]
fn load_tk_dialect() {
    crate::install_surfaces();
    // Tk is part of the always-known base registry now, so it is present
    // by default and a later `load_surface(Tk)` is an idempotent no-op.
    let reg = CommandRegistry::build_default();
    assert!(
        reg.get("grid").is_some(),
        "Tk commands are loaded by default"
    );
    let base_count = reg.len();
    let mut reg2 = CommandRegistry::build_default();
    reg2.load_surface(SurfaceLayer::Package("Tk"));
    assert_eq!(
        reg2.len(),
        base_count,
        "loading the Tk surface is a no-op after the default load"
    );
}

#[test]
fn command_prefixes_cover_tcllib_callbacks() {
    crate::install_surfaces();
    // tcllib callback tails wired in the deferred pass.  Fixed arities are
    // ground-truthed against the package man pages; ambiguous/variadic tails
    // are Unknown (reference-only).
    let reg = CommandRegistry::build_default();

    // `struct::list split seq cmdprefix` — the twin of filter: cmdprefix(el).
    assert_eq!(
        reg.command_prefixes("struct::list", &["split", "$s", "cb"]),
        vec![(2, AppendedArity::Exactly(1))],
    );
    // `fileutil::find basedir filtercmd` — filtercmd(name).  Shorter forms
    // carry no prefix (idx≥argc dropped).
    assert_eq!(
        reg.command_prefixes("fileutil::find", &["/base", "flt"]),
        vec![(1, AppendedArity::Exactly(1))],
    );
    assert!(
        reg.command_prefixes("fileutil::find", &["/base"])
            .is_empty(),
        "the basedir-only fileutil::find form has no filter prefix",
    );

    // generator functional ops: reference-only (multi-value yield ⇒ Unknown).
    assert_eq!(
        reg.command_prefixes("generator", &["map", "fn", "$g"]),
        vec![(1, AppendedArity::Unknown)],
    );
    assert_eq!(
        reg.command_prefixes("generator", &["filter", "pred", "$g"]),
        vec![(1, AppendedArity::Unknown)],
    );

    // math::calculus func callbacks (man-page-pinned fixed arities).
    assert_eq!(
        reg.command_prefixes("math::calculus::integral", &["0", "1", "100", "f"]),
        vec![(3, AppendedArity::Exactly(1))],
    );
    assert_eq!(
        reg.command_prefixes("math::calculus::integral3D", &["xi", "yi", "zi", "f"]),
        vec![(3, AppendedArity::Exactly(3))],
    );
    // `newtonRaphson func deriv initval` — two prefixes, each f(x).
    assert_eq!(
        reg.command_prefixes("math::calculus::newtonRaphson", &["f", "d", "0.5"]),
        vec![
            (0, AppendedArity::Exactly(1)),
            (1, AppendedArity::Exactly(1)),
        ],
    );
    // `math::probopt::pso function bounds ?args?` — objective(coordVec).
    assert_eq!(
        reg.command_prefixes("math::probopt::pso", &["obj", "bnds", "-iter", "50"]),
        vec![(0, AppendedArity::Exactly(1))],
    );

    // log message-writer callbacks — `cmd level text` (Exactly(2)).
    assert_eq!(
        reg.command_prefixes("log::lvCmd", &["debug", "writer"]),
        vec![(1, AppendedArity::Exactly(2))],
    );
    assert_eq!(
        reg.command_prefixes("log::lvCmdForall", &["writer"]),
        vec![(0, AppendedArity::Exactly(2))],
    );
    // `uevent::bind tag event command` — command(tag event ?details?).
    assert_eq!(
        reg.command_prefixes("uevent::bind", &["tag", "ev", "cb"]),
        vec![(2, AppendedArity::AtLeast(2))],
    );

    // `hook bind subject hook observer binding` — the 4-word set form names
    // a command prefix (Unknown appended: the count is whatever the matching
    // `hook call` passes); the shorter query forms name none.
    assert_eq!(
        reg.command_prefixes("hook", &["bind", "sub", "hk", "obs", "cb"]),
        vec![(4, AppendedArity::Unknown)],
    );
    assert!(
        reg.command_prefixes("hook", &["bind", "sub", "hk", "obs"])
            .is_empty(),
        "the 3-arg `hook bind` query form has no callback prefix",
    );

    // `processman::onexit id cmd` — `cmd` is a deferred *script* (`eval $cmd`,
    // 0 appended), NOT a command prefix: it must declare none.
    assert!(
        reg.command_prefixes("processman::onexit", &["$pid", "cb"])
            .is_empty(),
        "processman::onexit cmd is a script body, not a command prefix",
    );
    assert_eq!(
        reg.get("processman::onexit")
            .and_then(|s| s.arg_roles.iter().find(|(i, _)| *i == 1))
            .map(|(_, r)| *r),
        Some(ArgRole::Body),
        "processman::onexit cmd (index 1) must carry the Body script role",
    );
}

#[test]
fn tk_command_options_classified_prefix_vs_script() {
    crate::install_surfaces();
    // The Tk `script()→command_prefix` conversion (separate commit, highest
    // risk).  Locks in the classification: appended-arg callbacks are
    // prefixes (references / call-graph / W123 / arity); verbatim scripts and
    // percent-substitution callbacks stay `script()` (Body, not recorded as a
    // reference).  Ground truth: Tk 8.6/9.0 man pages.
    let reg = CommandRegistry::build_default();

    // PREFIXES — scroll callbacks append `first last` (2).
    for widget in ["listbox", "text", "canvas", "entry", "spinbox"] {
        assert_eq!(
            reg.command_prefixes(widget, &[".w", "-xscrollcommand", "cb"]),
            vec![(2, AppendedArity::Exactly(2))],
            "{widget} -xscrollcommand must be a prefix appending 2",
        );
    }
    // scale / ttk::scale append the new value (1).
    assert_eq!(
        reg.command_prefixes("scale", &[".s", "-command", "cb"]),
        vec![(2, AppendedArity::Exactly(1))],
    );
    assert_eq!(
        reg.command_prefixes("ttk::scale", &[".s", "-command", "cb"]),
        vec![(2, AppendedArity::Exactly(1))],
    );
    // scrollbar -command: `moveto frac` (2) or `scroll n units` (3).
    assert_eq!(
        reg.command_prefixes("scrollbar", &[".sb", "-command", "cb"]),
        vec![(
            2,
            AppendedArity::OneOf(tcl_registry::AppendedAritySet::from_sorted_unique(&[2, 3]))
        )],
    );
    // menu -tearoffcommand appends the parent + torn-off menu paths (2).
    assert_eq!(
        reg.command_prefixes("menu", &[".m", "-tearoffcommand", "cb"]),
        vec![(2, AppendedArity::Exactly(2))],
    );

    // NOT prefixes — verbatim action scripts and percent-substitution
    // callbacks are `script()`, never recorded as a command reference.
    for (widget, opt) in [
        ("button", "-command"),
        ("checkbutton", "-command"),
        ("radiobutton", "-command"),
        ("menu", "-command"),
        ("menu", "-postcommand"),
        ("ttk::combobox", "-postcommand"),
        ("spinbox", "-command"),         // percent-substitution (%W %s %d)
        ("spinbox", "-validatecommand"), // percent-substitution
        ("entry", "-validatecommand"),   // percent-substitution
        ("entry", "-invalidcommand"),    // percent-substitution
    ] {
        assert!(
            reg.command_prefixes(widget, &[".w", opt, "cb"]).is_empty(),
            "{widget} {opt} must stay a script, not a command prefix",
        );
    }
}

#[test]
fn bind_script_form_recurses_only_the_trailing_script() {
    crate::install_surfaces();
    // `bind $w <KeyPress> {…}` binds a script: the third
    // argument is a deferred event-handler body and must be recursed for
    // highlighting.  The `bind tag` / `bind tag sequence` query forms carry
    // no script and must not surface a Body.
    let reg = CommandRegistry::build_default();
    assert_eq!(
        reg.arg_indices_for_role("bind", &["$w", "<KeyPress>", "{…}"], ArgRole::Body),
        vec![2],
        "the trailing script of the three-argument form is a body",
    );
    // The `+script` append form is still the trailing argument.
    assert_eq!(
        reg.arg_indices_for_role("bind", &[".b", "<Enter>", "+{puts hi}"], ArgRole::Body),
        vec![2],
    );
    assert!(
        reg.arg_indices_for_role("bind", &["$w"], ArgRole::Body)
            .is_empty(),
        "the single-tag query form has no script",
    );
    assert!(
        reg.arg_indices_for_role("bind", &["$w", "<KeyPress>"], ArgRole::Body)
            .is_empty(),
        "the tag+sequence query form has no script",
    );
}

#[test]
fn wm_protocol_handler_is_a_body() {
    crate::install_surfaces();
    // `wm protocol . WM_DELETE_WINDOW {script}` registers a deferred
    // handler script as its third argument; the query forms carry none.
    let reg = CommandRegistry::build_default();
    assert_eq!(
        reg.arg_indices_for_role(
            "wm",
            &["protocol", ".", "WM_DELETE_WINDOW", "{exit}"],
            ArgRole::Body,
        ),
        // subcommand path offsets by +1 for the `protocol` word.
        vec![3],
        "the wm protocol handler command is a script body",
    );
    assert!(
        reg.arg_indices_for_role("wm", &["protocol", ".", "WM_DELETE_WINDOW"], ArgRole::Body)
            .is_empty(),
        "the two-argument `wm protocol window name` query form has no script",
    );
    assert!(
        reg.arg_indices_for_role("wm", &["protocol", "."], ArgRole::Body)
            .is_empty(),
        "the one-argument `wm protocol window` query form has no script",
    );
}

#[test]
fn canvas_bind_subcommand_script_is_a_body() {
    crate::install_surfaces();
    let reg = callback_metadata_registry();
    for (arguments, expected) in [
        (&["bind", "item", "<Button>", "{p}"][..], vec![3]),
        (&["bind", "item", "<Button>"][..], Vec::new()),
    ] {
        let invocation = reg
            .resolve_instance_invocation("canvas", ".canvas", arguments, None)
            .expect("provided canvas instance method");
        let roles = invocation
            .argument_roles()
            .0
            .into_iter()
            .filter_map(|(at, role)| {
                (role == ArgRole::Body)
                    .then_some(usize::from(at) + invocation.semantics.argument_offset)
            })
            .collect::<Vec<_>>();
        assert_eq!(roles, expected, "{arguments:?}");
    }
}

#[test]
fn text_tag_bind_script_is_a_body() {
    crate::install_surfaces();
    // `pathName tag bind tagName sequence script` binds a deferred
    // event-handler script as its trailing word.
    let reg = tcl_registry::model::semantic::SemanticContext::for_environment("tk").commands();
    let roles = |arguments: &[&str]| {
        let invocation = reg
            .resolve_instance_invocation("text", ".t", arguments, reg.own_surface_query())
            .expect("provided text instance method");
        invocation
            .argument_roles()
            .0
            .into_iter()
            .filter_map(|(index, role)| {
                (role == ArgRole::Body)
                    .then_some(usize::from(index) + invocation.semantics.argument_offset)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(roles(&["tag", "bind", "sel", "<Key>", "{p}"]), vec![4]);
    assert_eq!(roles(&["tag", "add", "sel", "1.0", "end"]).len(), 0);
    let unprovided = CommandRegistry::build_default()
        .project_for_profile(DialectProfile::find("tcl8.6").unwrap());
    assert!(
        unprovided
            .resolve_instance_invocation(
                "text",
                ".t",
                &["tag", "bind", "sel", "<Key>", "{p}"],
                unprovided.own_surface_query()
            )
            .is_none()
    );
}

#[test]
fn source_executable_value_absence_keeps_data_role_ambiguity_separate() {
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    use tcl_registry::resolved_invocation::SourceExecutableValueCapability::{
        Absent, MayContain, Unproven,
    };
    crate::install_surfaces();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let single_payload = [Dynamic];
    let single = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(Literal("puts"), &single_payload),
            None,
        )
        .resolved()
        .unwrap();
    assert_eq!(single.authored_source_argument_roles(), (Vec::new(), true));
    assert_eq!(single.authored_source_executable_value_capability(), Absent);
    // With two words the first can be either the flag or a channel.
    let payload = [Dynamic, Dynamic];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(Literal("puts"), &payload),
            None,
        )
        .resolved()
        .unwrap();
    assert!(!selected.authored_source_argument_roles().1);
    assert_eq!(
        selected.authored_source_executable_value_capability(),
        Absent
    );
    // Public summaries do not author the private command capability.
    let mut reported = selected;
    reported.semantics.arg_roles = &[(0, tcl_registry::ArgRole::Body)];
    assert_eq!(
        reported.authored_source_executable_value_capability(),
        Absent
    );
    for (head, arguments) in [
        ("after", &["0", "set", "x", "1"][..]),
        ("apply", &["{} {set x 1}"][..]),
        ("lsort", &["-command", "compare", "a b"][..]),
        ("button", &[".b", "-command", "set x 1"][..]),
    ] {
        let selected = registry.resolve_invocation(head, arguments, None).unwrap();
        assert_eq!(
            selected.authored_source_executable_value_capability(),
            MayContain,
            "{head}"
        );
    }
    let unknown = [Dynamic, Literal("x")];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(Literal("namespace"), &unknown),
            None,
        )
        .resolved()
        .unwrap();
    assert_eq!(
        selected.authored_source_executable_value_capability(),
        Unproven
    );
    registry.insert(tcl_registry::CommandSpec {
        name: "unclassified_layout",
        arg_role_resolver: Some(|_| vec![(0, tcl_registry::ArgRole::Body)]),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let selected = registry
        .resolve_invocation("unclassified_layout", &["value"], None)
        .unwrap();
    assert_eq!(
        selected.authored_source_executable_value_capability(),
        Unproven
    );
}

#[test]
fn frozen_source_retention_does_not_drop_body_valued_callback_options() {
    use tcl_registry::resolved_invocation::SourceCallbackRetention::Unproven;
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let selected = registry
        .resolve_invocation("button", &[".b", "-command", "puts hi"], None)
        .expect("real Tk deferred-script option descriptor");
    assert!(
        selected
            .semantics
            .options
            .available()
            .any(|option| option.name == "-command"
                && option.value_role() == Some(tcl_registry::ArgRole::Body))
    );
    for facts in [selected.facts(), selected.facts_after_success()] {
        assert_eq!(facts.source_callback_retention(), Unproven);
    }
}

#[test]
fn command_prefixes_carry_verified_arities() {
    crate::install_surfaces();
    // Ground-truthed vs real tclsh (stable 8.6→9.0). `command_prefixes`
    // is the single source of truth for both the position and the
    // appended arity.
    let reg = CommandRegistry::build_default();
    // `lsort -command cmp {a b}` → cmp invoked as `cmp x y` (2 appended).
    assert_eq!(
        reg.command_prefixes("lsort", &["-command", "cmp", "{a b}"]),
        vec![(1, AppendedArity::Exactly(2))],
    );
    // `socket -server accept 9000` → accept invoked as `accept ch a p` (3).
    assert_eq!(
        reg.command_prefixes("socket", &["-server", "accept", "9000"]),
        vec![(1, AppendedArity::Exactly(3))],
    );
    // Positional: `tcltest::customMatch mode cmd`
    // → `cmd expected actual` (2).
    assert_eq!(
        reg.command_prefixes("tcltest::customMatch", &["exact", "cmp"]),
        vec![(1, AppendedArity::Exactly(2))],
    );
    // Dynamic resolver: `selection handle window cmd` → the
    // last arg, invoked as `cmd offset maxChars` (2).
    assert_eq!(
        reg.command_prefixes("selection", &["handle", ".w", "getData"]),
        vec![(2, AppendedArity::Exactly(2))],
    );
}

#[test]
fn selection_handle_command_is_a_command_prefix() {
    crate::install_surfaces();
    // `selection handle window command` — the trailing command is a
    // prefix Tk appends offset/maxChars to, not a recursed script body.
    let reg = CommandRegistry::build_default();
    assert_eq!(
        reg.arg_indices_for_role(
            "selection",
            &["handle", ".w", "getData"],
            ArgRole::CommandPrefix
        ),
        vec![2],
        "the selection handle command prefix is captured",
    );
    assert!(
        reg.arg_indices_for_role("selection", &["handle", ".w", "getData"], ArgRole::Body)
            .is_empty(),
        "a command prefix is not recursed as a script body",
    );
    // With leading option/value pairs the command is still the last arg.
    assert_eq!(
        reg.arg_indices_for_role(
            "selection",
            &["handle", "-format", "STRING", ".w", "getData"],
            ArgRole::CommandPrefix,
        ),
        vec![4],
    );
}

#[test]
fn arg_indices_for_role_command_prefix_matches_command_prefixes() {
    crate::install_surfaces();
    // The delegation invariant: `arg_indices_for_role(CommandPrefix)` is
    // exactly the positions `command_prefixes` reports — so highlighting,
    // param-traits, and the call-reference extractor never drift.
    let reg = CommandRegistry::build_default();
    for (name, args) in [
        ("lsort", &["-command", "cmp", "{a b}"][..]),
        ("socket", &["-server", "accept", "9000"][..]),
        ("tcltest::customMatch", &["exact", "cmp"][..]),
        ("selection", &["handle", ".w", "getData"][..]),
        ("regsub", &["-command", "re", "s", "cb"][..]),
        ("namespace", &["unknown", "handler"][..]),
        ("package", &["unknown", "handler"][..]),
        ("coroinject", &["myCoro", "cb", "x"][..]),
    ] {
        let via_role = reg.arg_indices_for_role(name, args, ArgRole::CommandPrefix);
        let via_prefixes: Vec<usize> = reg
            .command_prefixes(name, args)
            .into_iter()
            .map(|(i, _)| i)
            .collect();
        assert_eq!(via_role, via_prefixes, "delegation mismatch for {name}");
    }
}

#[test]
fn original_teardown_source_layout_uses_selected_effective_argv() {
    use tcl_registry::InvocationWord::{Expanded, Literal};
    crate::install_surfaces();
    let owner = tcl_registry::model::ingress::resolve_environment("tk").default_context_registry();
    let selected =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            owner.commands().facts(),
            Some(owner.context()),
            tcl_registry::InvocationWords::structured(
                Literal("destroy"),
                &[Literal(".root"), Literal(".root.child")],
            ),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .expect("selected Tk teardown descriptor");
    assert_eq!(
        selected
            .authored_source_teardown_arguments()
            .map(|layout| layout.arguments),
        Some(0..2)
    );

    let expanded =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            owner.commands().facts(),
            Some(owner.context()),
            tcl_registry::InvocationWords::structured(Literal("destroy"), &[Expanded]),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .expect("selected expanded Tk teardown descriptor");
    assert!(expanded.authored_source_teardown_arguments().is_none());
}

use tcl_registry::model::semantic::{SemanticContext, resolve_structured_invocation_in_context};
use tcl_registry::{InvocationResolutionUnresolved, InvocationWords};

#[test]
fn a_head_the_environment_does_not_provide_is_an_unknown_literal_head() {
    crate::install_surfaces();
    // I4: the binding proof, not merely mask membership. `tk_popup` is in
    // the iRules generation's store (the store is shared) but nothing
    // declares it for the iRules environment, so an iRules context must
    // decline it exactly as an absent store spec would.
    let context = SemanticContext::for_environment("f5-irules");
    let commands = context.commands();
    let args: Vec<&str> = vec![".m", "1", "2"];
    let resolution = resolve_structured_invocation_in_context(
        commands,
        Some(context),
        InvocationWords::literals("tk_popup", &args),
    );
    assert!(
        matches!(
            resolution.unresolved(),
            Some(InvocationResolutionUnresolved::UnknownLiteralHead {
                spelling: "tk_popup"
            })
        ),
        "expected an unknown-literal-head decline, got {resolution:?}"
    );
    // Omitting the context retains the attached store's selected profile;
    // it cannot manufacture a Tk provider in the iRules environment.
    assert!(
        resolve_structured_invocation_in_context(
            commands,
            None,
            InvocationWords::literals("tk_popup", &args),
        )
        .resolved()
        .is_none()
    );
    // The explicitly ambient Tk provider admits the same availability
    // query. This is catalogue availability, not an execution body proof.
    let loaded = SemanticContext::for_environment("tk");
    assert!(
        resolve_structured_invocation_in_context(
            loaded.commands(),
            Some(loaded),
            InvocationWords::literals("tk_popup", &args),
        )
        .resolved()
        .is_some()
    );
}
