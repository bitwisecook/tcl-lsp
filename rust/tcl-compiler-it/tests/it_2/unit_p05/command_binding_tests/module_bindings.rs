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

//! The may-state: copy-on-write forks, procedure deltas, embedded heads and namespace resolution.

use super::*;

#[test]
fn exact_procedure_delta_retains_non_binding_opacity() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    let mut external_proc = reg.get("proc").expect("core proc spec").clone();
    external_proc.traits |= tcl_registry::Traits::LOADS_EXTERNAL_UNIT;
    reg.insert(external_proc);

    // The leading command ensures the observed state already exists when
    // the exact definition runs. A one-key fast path here would suppress
    // the ordinary observation and lose the external-unit opacity that
    // accompanies the otherwise-exact Define(Procedure).
    let cu = CompilationUnit::build_for(
        "set marker 1\nproc created {} {return ok}",
        reg.facts(),
        false,
    );
    assert!(
        scan_module_command_mutations(&cu.ir_module, reg.facts()).has_dynamic_mutation(),
        "the historical mutation projection must retain external-unit opacity"
    );
}

#[test]
fn exact_procedure_delta_retains_immediate_body_binding_mutation() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    let mut immediate_proc = reg.get("proc").expect("core proc spec").clone();
    immediate_proc
        .traits
        .remove(tcl_registry::Traits::DEFERS_BODY);
    immediate_proc.frame_effect = Some(tcl_registry::FrameEffectSpec {
        level_word: tcl_registry::FrameLevelWord::None,
        layout: tcl_registry::FrameArgLayout::ScriptInCurrentFrame,
    });
    reg.insert(immediate_proc);

    // This authored Proc-lowering operation both defines `created` and
    // immediately evaluates its body. The nested definition changes a
    // second binding without necessarily growing any non-binding axis:
    // both procedure bodies can already be present in the module inventory.
    let cu = CompilationUnit::build_for(
        "set marker 1\nproc created {} {proc set {} {return hijacked}}",
        reg.facts(),
        false,
    );
    assert!(
        !scan_module_command_mutations(&cu.ir_module, reg.facts()).trusts("set"),
        "the historical view must retain the immediately evaluated body's builtin redefinition"
    );
}

#[test]
fn narrow_proc_binding_projection_excludes_unavailable_body_opacity() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    let mutations = mutations(
        "set ::auto_index(missing_command) {source lib.tcl}\nmissing_command argument\nproc retained {} {return ok}",
    );
    assert!(
        mutations.has_dynamic_mutation(),
        "an unresolved command may load code that changes builtin trust"
    );
}

#[test]
fn narrow_proc_binding_projection_tracks_dynamic_rebinding_subjects() {
    crate::install_surfaces();
    let mutations =
        mutations("set name retained\nrename $name saved\nproc retained {} {return ok}");
    assert!(mutations.has_dynamic_mutation());
    assert!(!mutations.trusts_proc_binding("::retained"));
}

#[test]
fn narrow_proc_binding_projection_retains_static_namespace_candidates() {
    crate::install_surfaces();
    let mutations = mutations("namespace eval ::n {rename retained saved}");
    assert!(!mutations.trusts_proc_binding("::n::retained"));
    assert!(
        !mutations.trusts_proc_binding("::retained"),
        "the legacy source scan also records a global fallback candidate"
    );
}

#[test]
fn embedded_non_body_ensemble_leaf_preserves_command_trust() {
    crate::install_surfaces();
    let mutations = mutations("proc p {} {set x [namespace qualifiers ::a::b]}");
    assert!(
        !mutations.has_dynamic_mutation(),
        "a resolved non-body namespace leaf must not inherit the root's dynamic-body opacity"
    );
    assert!(mutations.trusts("namespace"));
    assert!(mutations.trusts("self"));
}

#[test]
fn namespace_code_captures_direct_and_embedded_bodies_without_replaying_them() {
    crate::install_surfaces();
    for source in [
        "namespace code {rename set saved_set}",
        "set body {rename set saved_set}\nset callback [namespace code $body]",
    ] {
        assert!(
            !mutations(source).has_dynamic_mutation(),
            "namespace code stores rather than executes its body: {source}"
        );
        assert!(
            !resolves_to(source, "::saved_set", "::set"),
            "a captured namespace code body must not mutate bindings now: {source}"
        );
        assert!(resolves_to(source, "set", "::set"), "{source}");
    }
}

#[test]
fn evaluated_body_interpreter_realm_preserves_only_proven_parent_bindings() {
    crate::install_surfaces();
    for source in [
        "interp create slave\ninterp eval slave {set x 99}",
        "interp create slave\ninterp eval slave {puts child}",
    ] {
        assert!(
            !untouched_builtin_unproved(source),
            "a harmless readable body in a named child leaves the parent command table unchanged: {source}"
        );
    }

    for source in [
        "interp eval {} {rename set saved_set}",
        "set child slave\ninterp eval $child {set x 99}",
        "interp create slave\ninterp eval slave {rename set saved_set}",
    ] {
        assert!(
            untouched_builtin_unproved(source),
            "a current, unknown, or command-mutating child body must fail closed: {source}"
        );
    }
}

#[test]
fn namespace_resolution_transitions_widen_but_creation_and_export_do_not() {
    crate::install_surfaces();
    for source in [
        "namespace eval ::n {}",
        "namespace eval ::n {namespace export *}",
        "set name v\nglobal $name",
        "set name v\nvariable $name",
        "set ns ::n\nnamespace upvar $ns v local",
        "set pattern *\nnamespace export $pattern",
    ] {
        assert!(
            !mutations(source).changes_command_resolution(),
            "a namespace or variable-cell transition that preserves lookup must stay closed: {source}"
        );
    }

    for source in [
        "namespace delete ::n",
        "namespace import -force ::m::*",
        "namespace forget ::m::*",
        "namespace path {::m}",
        "namespace unknown handler",
        "set value ::m\nnamespace path $value",
        "set value handler\nnamespace unknown $value",
    ] {
        assert!(
            mutations(source).changes_command_resolution(),
            "a resolution-changing namespace transition must fail closed: {source}"
        );
    }
}

#[test]
fn namespace_resolution_impact_survives_embedding_and_alias_prefixes() {
    crate::install_surfaces();
    for source in [
        "set result [namespace delete ::n]",
        "set result [namespace import -force ::m::*]",
        "set result [namespace forget ::m::*]",
        "set result [namespace path {::m}]",
        "set result [namespace unknown handler]",
        "interp alias {} mutate {} namespace delete\nmutate ::n",
        "interp alias {} mutate {} namespace import -force\nmutate ::m::*",
        "interp alias {} mutate {} namespace forget\nmutate ::m::*",
        "interp alias {} mutate {} namespace path\nmutate {::m}",
        "interp alias {} mutate {} namespace unknown\nmutate handler",
    ] {
        let mutations = mutations(source);
        assert!(
            mutations.changes_command_resolution(),
            "resolved nested dispatch must reach the shared mutation projection: {source}"
        );
        assert!(
            !mutations.has_dynamic_mutation(),
            "namespace lookup provenance must not become an unrelated dynamic proc rebinding: {source}"
        );
    }

    for source in [
        "set result [namespace export *]",
        "interp alias {} ensure_n {} namespace eval ::n {}\nensure_n",
        "interp alias {} export_any {} namespace export\nexport_any *",
    ] {
        assert!(
            !mutations(source).changes_command_resolution(),
            "Ensure and Export preserve existing command resolution: {source}"
        );
    }
}

#[test]
fn external_unit_execution_widens_direct_and_embedded_command_bindings() {
    crate::install_surfaces();
    for source in [
        "source external.tcl",
        "set result [source external.tcl]",
        "load extension.so",
        "set result [load extension.so]",
        "auto_load widget",
        "set result [auto_load widget]",
        "auto_import pkg::*",
        "set result [auto_import pkg::*]",
        "package require Example",
        "set result [package require Example]",
    ] {
        assert!(
            mutations(source).has_dynamic_mutation(),
            "unavailable external code may mutate any command binding: {source}"
        );
    }
}

/// Run from a script, the stock `unknown` only tries `auto_load` and then
/// raises "invalid command name" (`library/init.tcl`, Tcl 8.4.20 through
/// 9.1.0). With no autoload index the analysis can see, an unresolved
/// dispatch defines nothing and the command table stays known. Writing an
/// index input, or a handler whose body is not the stock one, keeps the
/// table open.
#[test]
fn an_unresolved_dispatch_widens_only_through_a_visible_autoload_index() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let opaque = |source: &str| {
            let reg = CommandRegistry::build_default()
                .project_for_profile(tcl_dialect::DialectProfile::find(dialect).unwrap());
            let cu = CompilationUnit::build_for(source, reg.facts(), false);
            scan_module_command_mutations(&cu.ir_module, reg.facts()).has_dynamic_mutation()
        };
        for source in [
            "unknown missing_command",
            "missing_command argument",
            "set result [missing_command argument]",
            "catch {missing_command argument}\nproc local_command {} {return ok}\nlocal_command",
            "rename unknown {}\nmissing_command argument",
            "interp alias {} unknown {} puts\nmissing_command argument",
        ] {
            assert!(!opaque(source), "{dialect}: {source}");
        }
        for source in [
            "set auto_index(missing_command) {source lib/missing.tcl}\nmissing_command",
            "lappend auto_path lib\nmissing_command",
            "proc unknown {command args} {rename $command saved_command}\nmissing_command",
        ] {
            assert!(opaque(source), "{dialect}: {source}");
        }
    }
}

#[test]
fn a_missing_root_binding_dispatches_through_the_live_unknown_handler() {
    crate::install_surfaces();
    let source = "rename unknown old_unknown\n\
             interp alias {} unknown {} rename expr\n\
             proc maybe {} {}\n\
             rename maybe {}\n\
             maybe";
    assert!(
        !mutations(source).trusts("expr"),
        "calling the missing command must execute the replacement unknown prefix and move expr"
    );
    assert!(
        resolves_to(source, "maybe", "::expr"),
        "the unknown prefix must move expr onto the missing spelling"
    );

    let proof = probe("rename unknown {}\nmissing_command", "missing_command");
    assert_eq!(
        proof.targets,
        [] as [tcl_compiler::command_binding::SourceCommandTarget; 0]
    );
    assert!(!proof.unknown);
}

#[test]
fn indeterminate_ensemble_dispatch_widens_direct_and_embedded_bodies() {
    crate::install_surfaces();
    for source in [
        "set op eval\nnamespace $op ::n {rename set saved_set}",
        "set op eval\nset result [namespace $op ::n {rename set saved_set}]",
    ] {
        assert!(
            mutations(source).has_dynamic_mutation(),
            "a dynamic subcommand can select a body-bearing leaf: {source}"
        );
    }
}
