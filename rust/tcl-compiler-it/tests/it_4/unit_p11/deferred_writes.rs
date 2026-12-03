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

//! Moved from `tcl-compiler/src/deferred_writes.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir::{DeferredWrites, Module};
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_lexer::LexerConfig;
use tcl_registry::CommandRegistry;

fn writes(source: &str) -> DeferredWrites {
    let context =
        tcl_compiler::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_compiler::environment_ingress::resolve_environment("tcl").unit_profile();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        LexerConfig::for_file_grammar(profile.grammar),
    );
    let module = tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(
            context.commands().facts(),
            input.lexer_config(),
        )
        .with_resolved_analysis_input(input),
        source,
    );
    module.deferred_writes.clone()
}

fn names(source: &str) -> Vec<String> {
    writes(source).names.into_iter().collect()
}

#[test]
fn supplied_own_frame_definitions_are_not_deferred_callbacks() {
    crate::install_surfaces();
    let environment = tcl_compiler::environment_ingress::resolve_environment("tcl8.6");
    let context = environment.default_context_registry();
    let registry = context.commands();
    let profile = environment.unit_profile();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        "proc p {} \"set local VALUE\"",
        registry.facts(),
        false,
        profile,
    );
    let module = &unit.ir_module;
    assert!(module.source_metadata_input.is_some());
    assert!(module.source_entry().native_entry.is_none());
    assert!(module.original_source_procedure_bodies().next().is_some());
    assert!(module.deferred_writes.clone().is_clear());
    assert!(
        !module
            .facts
            .original_native_declaration_body_units
            .is_empty(),
        "genuine retained Native source declaration card"
    );
}

#[test]
fn authored_procedure_body_is_not_a_callback_without_a_native_card() {
    crate::install_surfaces();
    let environment = tcl_compiler::environment_ingress::resolve_environment("tcl8.4");
    let context = environment.default_context_registry();
    let registry = context.commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        "proc p {} {set result [expr {2 + 2}]; return $result}",
        registry.facts(),
        false,
        environment.unit_profile(),
    );
    let module = &unit.ir_module;
    assert_eq!(module.procedures.len(), 1);
    assert!(
        module
            .facts
            .original_native_declaration_body_units
            .is_empty()
    );
    assert!(module.deferred_writes.clone().is_clear());

    let callback_unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        "proc p {} {after 10 {set ::done VALUE}}",
        registry.facts(),
        false,
        environment.unit_profile(),
    );
    let effects = callback_unit.ir_module.deferred_writes.clone();
    assert!(effects.any || effects.names.contains("done"));
}

#[test]
fn supplied_own_frame_bodies_keep_nested_callback_and_unknown_write_barriers() {
    crate::install_surfaces();
    let environment = tcl_compiler::environment_ingress::resolve_environment("tcl8.6");
    let context = environment.default_context_registry();
    let registry = context.commands();
    let profile = environment.unit_profile();
    for source in [
        "proc p {} {after 10 {set ::done VALUE}}",
        "proc p {} {trace add variable ::watched write {set ::done VALUE}}",
    ] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
            source,
            registry.facts(),
            false,
            profile,
        );
        assert!(
            unit.ir_module
                .original_source_procedure_bodies()
                .next()
                .is_some()
        );
        let effects = unit.ir_module.deferred_writes.clone();
        assert!(
            effects.any || effects.names.contains("done"),
            "{source}: {effects:?}"
        );
    }
    for source in [
        "after 10 $script",
        "proc p {} $body",
        "proc p {} {after 10 $script}",
    ] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
            source,
            registry.facts(),
            false,
            profile,
        );
        assert!(unit.ir_module.deferred_writes.clone().any, "{source}");
    }
    // A closed call to a source procedure registers only what that
    // procedure's own scanned body registers: this `after` is the empty
    // procedure the module defines, not the event-loop command.
    let shadowed = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        "proc after args {}; after 10 {set ::done VALUE}",
        registry.facts(),
        false,
        profile,
    );
    let effects = shadowed.ir_module.deferred_writes.clone();
    assert!(!effects.any && effects.names.is_empty(), "{effects:?}");
}

#[test]
fn lambda_deferred_writes_retain_module_metadata_and_refuse_withdrawn_input() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context =
        tcl_compiler::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let profile = tcl_compiler::environment_ingress::resolve_environment("tcl").unit_profile();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        LexerConfig::for_file_grammar(profile.grammar),
    );
    let source = "after 10 {apply {{} {set ::done 1}}}";
    let module = tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(registry.facts(), input.lexer_config())
            .with_resolved_analysis_input(input.clone()),
        source,
    );
    assert!(module.source_entry().native_entry.is_none());
    assert!(module.deferred_writes.clone().names.contains("done"));
}

fn supplied_module(
    source: &str,
    context: &std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> Module {
    let profile = tcl_compiler::environment_ingress::resolve_environment("tcl").unit_profile();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(context),
        LexerConfig::for_file_grammar(profile.grammar),
    );
    tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(
            context.commands().facts(),
            input.lexer_config(),
        )
        .with_resolved_analysis_input(input),
        source,
    )
}

#[test]
fn deferred_source_installers_keep_original_horizons_and_literal_names() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Conditional source names only; the retained world is the installer's,
    // not an observation of the command table when a future callback runs.
    let context =
        tcl_compiler::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    let module = supplied_module(
        "after 1 {set before VALUE}; proc set args {}; after 1 {set hidden VALUE}",
        &context,
    );
    assert!(module.source_entry().native_entry.is_none());
    let effects = module.deferred_writes.clone();
    assert!(effects.names.contains("before"));
    assert!(!effects.names.contains("hidden"));
    assert!(
        effects.any,
        "user callback command retains its unknown effects"
    );

    let module = supplied_module(
        "rename set moved; interp alias {} put {} moved {$literal}; after 1 {put VALUE}",
        &context,
    );
    let effects = module.deferred_writes.clone();
    assert!(effects.names.contains("$literal"));
    assert!(!effects.names.contains("literal"));
}

#[test]
fn deferred_source_installers_use_actual_availability_and_refuse_missing_input() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let mut registry = CommandRegistry::build_default();
    let installer = registry.get("after").unwrap().clone();
    registry.insert(tcl_registry::CommandSpec {
        name: "later",
        surface: registry.get("dict").unwrap().surface,
        ..installer
    });
    let commands = registry.snapshot().shared_registry();
    let current = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(std::sync::Arc::clone(&commands)),
    );
    let older = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4").with_command_store(commands),
    );
    for (context, expected) in [(&current, true), (&older, false)] {
        let module = supplied_module("later 1 {set done VALUE}", context);
        let effects = module.deferred_writes.clone();
        assert_eq!(effects.names.contains("done"), expected, "{effects:?}");
        if !expected {
            assert!(effects.any, "unavailable installer keeps its residual");
        }
    }
}

/// The callbacks `after`, `after idle`, `trace`, `bind`, `fileevent`,
/// `chan event` and `interp bgerror` each write a name the scan reports,
/// the leading `::` stripped.
#[test]
fn a_callback_script_names_what_it_writes() {
    crate::install_surfaces();
    for source in [
        "after 100 { set done 1 }",
        "after idle {set ::done 1}",
        "trace add variable x write { set ::done 1 ;# }",
        "bind . <Key> { set done 1 }",
        "fileevent stdin readable { set done 1 }",
        "chan event stdin readable { set done 1 }",
        "interp bgerror {} { set done 1 ;# }",
        "set id [after 100 { set done 1 }]",
        "proc p {} { after 100 { set done 1 } }",
    ] {
        assert_eq!(names(source), ["done"], "{source}");
    }
}

/// Whatever the callback writes counts — a command's variable-name words,
/// a nested body, a substitution, an element, and the `global`, `upvar`
/// and `variable` a script declares.
#[test]
fn a_callback_writes_through_every_shape_of_command() {
    crate::install_surfaces();
    assert_eq!(
        names("after 1 { incr n; append s x; lappend l 1; unset u; array set a {k v} }"),
        ["a", "l", "n", "s", "u"]
    );
    assert_eq!(names("after 1 { if {1} { set inner 1 } }"), ["inner"]);
    assert_eq!(names("after 1 { puts [set got 1] }"), ["got"]);
    assert_eq!(names("after 1 { set e(k) 1 }"), ["e", "e(k)"]);
    assert_eq!(names("after 1 { global g; set g 1 }"), ["g"]);
    assert_eq!(
        names("after 1 { upvar #0 target alias; set alias 1 }"),
        ["alias", "target"]
    );
    assert_eq!(
        names("after 1 { foreach {k v} $l { puts $k } }"),
        ["k", "v"]
    );
}

/// A definition's body runs in a frame of its own, and a script that only
/// reads, or is not stored, writes nothing a callback could change.
#[test]
fn a_definition_a_read_and_a_script_run_now_are_no_callback_write() {
    crate::install_surfaces();
    assert!(writes("proc p {} { set local 1 }").is_clear());
    assert!(writes("after 1 { proc p {} { set local 1 } }").is_clear());
    assert!(writes("after 1 { puts $x }").is_clear());
    assert!(writes("catch { set x 1 }").is_clear());
    assert!(writes("trace remove variable x write cb").is_clear());
    assert!(writes("after cancel {set done 1}").is_clear());
    assert!(writes("after info").is_clear());
    assert!(writes("after 100").is_clear());
    assert!(writes("after 100 {puts [clock seconds]}").is_clear());
}

/// A callback that names a procedure of the module writes what the
/// procedure writes in the global frame, however it names the variable;
/// what it writes in its own frame is its own.
#[test]
fn a_callback_that_names_a_procedure_writes_what_the_procedure_writes_globally() {
    crate::install_surfaces();
    assert_eq!(
        names("proc tick {} { global done; set done 1 }\nafter 100 tick"),
        ["done"]
    );
    assert_eq!(
        names("proc tick {} { set ::done 1 }\nafter idle tick"),
        ["done"]
    );
    assert_eq!(
        names("proc tick {} { upvar #0 total t; incr t }\nfileevent stdin readable tick"),
        ["total"]
    );
    assert_eq!(
        names("proc tick {} { set ::done 1 }\nafter 1 { tick }"),
        ["done"]
    );
    assert!(writes("proc tick {} { set local 1 }\nafter 100 tick").is_clear());
    assert!(writes("proc tick {} { set ::done 1 }\ntick").is_clear());
}

/// A lambda a callback applies runs its body in a frame of its own, as a
/// procedure runs its body: what it writes in the global frame — through
/// `global`, a qualified name, `upvar #0`, a procedure it calls, a lambda
/// it applies or a callback it registers — is the callback's write, and
/// what it writes in its own frame is its own. A lambda the run time
/// computes may write anything.
#[test]
fn a_lambda_a_callback_applies_writes_what_its_body_writes_globally() {
    crate::install_surfaces();
    for source in [
        "after 10 {apply {{} {global done; set done 1}}}",
        "after 10 {apply {{} {set ::done 1}}}",
        "after 10 {apply {{} {upvar #0 done d; set d 1}}}",
        "after 10 {apply {{x} {global done; set done $x}} 1}",
        "after 10 [list apply {{x} {global done; set done $x}} 1]",
        "set id [after idle {apply {{} {global done; set done 1}}}]",
        "proc tick {} {global done; set done 1}\nafter 10 {apply {{} {tick}}}",
        "after 10 {apply {{} {apply {{} {global done; set done 1}}}}}",
        "after 10 {apply {{} {after 0 {set done 1}}}}",
        "proc tick {} {global done; foreach done {1} {}}\nafter 10 tick",
        "after 10 {apply {{} {global done; foreach done {1} {}}}}",
    ] {
        assert_eq!(names(source), ["done"], "{source}");
    }
    assert!(writes("after 10 {apply {{} {set local 1}}}").is_clear());
    assert!(writes("after 10 {apply {{x} {incr x}} 1}").is_clear());
    assert!(writes("after 10 {apply {{} {global done; puts $done}}}").is_clear());
    assert!(writes("after 10 {apply $lambda}").any);
    assert!(writes("after 10 {apply [lambda_of done]}").any);
}

/// A callback command that reaches the frame it runs in under names
/// nothing states may write any global: `argparse`, and a command the
/// document declares `-frame caller`. One declared `-frame own` or
/// `-frame none` is a command of the module's table that writes nothing
/// there, and one that states no frame effect is code the module cannot
/// see.
#[test]
fn a_callback_that_reaches_its_frame_by_unstated_names_writes_any_global() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let declared_writes = |stub: &str| {
        let source = format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub {stub}\n# tcl-lsp: stubs-end\n\
             set done 0\nafter 10 {{db_bind {{done}}}}\n"
        );
        let declared =
            tcl_compiler::analyser::utils::document_declared_surface(&source, None, "tcl8.6");
        let module = tcl_compiler::lowering::lower_to_ir_with(
            tcl_compiler::lowering::Lowerer::with_config(
                registry.facts(),
                LexerConfig::for_profile(registry.profile()),
            )
            .with_dialect(registry.profile())
            .with_declared_commands(Some(&declared)),
            &source,
        );
        module.deferred_writes.clone()
    };
    assert!(declared_writes("db_bind {spec} -frame caller").any);
    assert!(declared_writes("db_bind {spec}").any);
    assert!(declared_writes("db_bind {spec} -frame own").is_clear());
    assert!(declared_writes("db_bind {spec} -frame none").is_clear());
    assert!(writes("after 10 {argparse {done}}").any);
}

/// A callback spelled as a quoted word with no substitution, or as one
/// `[…]` substitution of a command the registry states builds a command
/// prefix, is read as the script it is.
#[test]
fn a_quoted_callback_and_a_built_command_prefix_are_read() {
    crate::install_surfaces();
    for source in [
        "after 100 \"set done 1\"",
        "after 100 [list set done 1]",
        "after 100 [list set done $value]",
        "button .b -command [list set done 1]",
        "set id [after 100 [list set done 1]]",
        "proc p {} { after 100 [list set ::done 1] }",
    ] {
        assert_eq!(names(source), ["done"], "{source}");
    }
    assert_eq!(
        names("proc tick {n} { set ::done $n }\nafter 100 [list tick $n]"),
        ["done"]
    );
}

/// A callback spelled as several words, which `after` concatenates like
/// `concat`, is read as the script they make: the tclsh 8.4 to 9.1 output of
/// each is the callback's `done`.
#[test]
fn a_callback_spelled_as_several_words_is_read_as_one_script() {
    crate::install_surfaces();
    for source in [
        "after 100 set done 1",
        "after idle set done 1",
        "after 100 incr done",
        "after 100 {set done} 1",
        "after 100 { set done 1 } { }",
        "set id [after 100 set done 1]",
        "proc p {} { after 100 set done 1 }",
        "after 1 {after 1 set done 1}",
    ] {
        assert_eq!(names(source), ["done"], "{source}");
    }
    assert_eq!(
        names("proc tick {} { set ::done 1 }\nafter 100 tick extra"),
        ["done"]
    );
}

/// A callback the scan cannot read may write any variable: a word the run
/// time computes, a substitution of a command that builds no command
/// prefix, a `{*}` expansion, a computed command head and a command the
/// module cannot name.
#[test]
fn a_callback_the_scan_cannot_read_may_write_any_variable() {
    crate::install_surfaces();
    for source in [
        "after 100 $script",
        "after idle $script",
        "after 100 [build $n]",
        "after 100 set done $v $w",
        "after 100 {*}[list set done 1]",
        "after 100 {*}$words",
        "after 100 {$cmd x}",
        "after 100 [list $cmd x]",
        "after 100 {eval $script}",
        "after 100 {eval [build]}",
        "after 1 {after 1 $script}",
        "after 100 finish",
        "after 100 {finish now}",
        "interp alias {} fin {} set done 1\nafter 100 fin",
        "trace add variable x write $callback",
        "fileevent stdin readable $handler",
        "bind . <Key> $handler",
        "button .b -command $command",
        "after 100 {set {*}$pair}",
    ] {
        assert!(writes(source).any, "{source}");
    }
}

/// What it can name leaves the rest alone: a command of the registry or a
/// procedure of the module, a callback that stores nothing, and a script
/// that is only read.
#[test]
fn a_callback_it_can_read_leaves_every_other_variable_alone() {
    crate::install_surfaces();
    for source in [
        "after 100 update",
        "after 100 {puts hi}",
        "proc tick {} { puts hi }\nafter 100 tick",
        "proc tick {} { puts hi }\nafter 100 [list tick $n]",
        "namespace eval ns { proc tick {} { puts hi }; after 100 tick }",
        "after cancel $script",
        "after cancel {set done 1}",
        "after info",
        "after 100",
        "after $delay",
        "trace remove variable x write $callback",
        "trace info variable x",
        "bind . <Key>",
        "fileevent stdin readable",
        "puts {*}$words",
    ] {
        assert!(writes(source).is_clear(), "{source}: {:?}", writes(source));
    }
}

/// An alias stores the command its target word and the words after it
/// make, read as that one command, however the target is spelled:
/// `string length` writes nothing and `set done 1` writes `done`. A target
/// word with nothing after it is read as the script it is, and `string`
/// alone selects no subcommand, so it may write anything.
#[test]
fn an_alias_target_and_the_words_after_it_are_one_command() {
    crate::install_surfaces();
    for source in [
        "interp alias {} safe {} string length",
        "interp alias {} safe {} ::string length",
        "interp alias {} count {} llength",
    ] {
        assert!(writes(source).is_clear(), "{source}: {:?}", writes(source));
    }
    assert_eq!(names("interp alias {} fin {} set done 1"), ["done"]);
    assert!(writes("interp alias {} safe {} string").any);
}

/// A callback that writes a name it computes may change any variable.
#[test]
fn a_computed_name_in_a_callback_may_write_any_variable() {
    crate::install_surfaces();
    assert!(writes("after 1 { set $n 1 }").any);
    assert!(!writes("after 1 { set n 1 }").any);
}
