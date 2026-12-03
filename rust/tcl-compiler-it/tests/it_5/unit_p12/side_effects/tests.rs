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
use tcl_compiler::side_effects::*;
use tcl_dialect::model::Family;
use tcl_dialect::model::SurfaceLayer;
use tcl_model::side_effects::{
    CalleeSummary, ConnectionSide, EffectRegion, StorageScope, StorageType,
};
use tcl_registry::CommandRegistry;
use tcl_registry::Traits;
use tcl_registry::side_effects::SideEffectTarget;

#[test]
fn http_uri_family_reads_http_state_region() {
    crate::install_surfaces();
    // `HTTP::uri` / `HTTP::path` / `HTTP::query` getters carry a
    // read-only `HttpUri` side effect, so they classify into the
    // `HTTP_STATE` *read* region. Without `side_effects` on their specs,
    // callgraph/dataflow reports `NONE` instead of
    // `HTTP_STATE`.
    let mut reg = tcl_registry::CommandRegistry::build_default();
    reg.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    for cmd in ["HTTP::uri", "HTTP::path", "HTTP::query"] {
        let ci = classify_side_effects(reg.facts(), cmd, &[], None, None);
        let (reads, writes) = ci.to_effect_regions();
        assert!(
            reads.contains(EffectRegion::HTTP_STATE),
            "{cmd}: reads should include HTTP_STATE, got {reads:?}"
        );
        assert!(
            !writes.contains(EffectRegion::HTTP_STATE),
            "{cmd}: getter form must not write HTTP_STATE, got {writes:?}"
        );
    }
}

#[test]
fn storage_type_default_scalar_for_unknown_command() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let args = vec![];
    assert_eq!(
        storage_type_for_command(registry.facts(), "nonexistentcmd", &args),
        StorageType::Scalar
    );
}

#[test]
fn storage_type_registry_backed_list_dict_array() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let args = vec![];
    // lappend / dict / array are declared with inferred storage
    // types in the registry and should be mapped through.
    assert_eq!(
        storage_type_for_command(registry.facts(), "lappend", &args),
        StorageType::List
    );
    assert_eq!(
        storage_type_for_command(registry.facts(), "dict", &args),
        StorageType::Dict
    );
    assert_eq!(
        storage_type_for_command(registry.facts(), "array", &args),
        StorageType::Array
    );
}

// classify_side_effects.

#[test]
fn classify_pure_expr() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(registry.facts(), "expr", &["{1 + 2}".into()], None, None);
    assert!(cse.pure);
    assert!(cse.deterministic);
    assert_eq!(cse.effects, [] as [tcl_model::side_effects::SideEffect; 0]);
}

#[test]
fn classify_set_write() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(
        registry.facts(),
        "set",
        &["x".into(), "42".into()],
        None,
        None,
    );
    assert!(!cse.pure);
    assert!(cse.writes_any());
    assert!(!cse.reads_any());
    let eff = &cse.effects[0];
    assert_eq!(eff.target, SideEffectTarget::Variable);
    assert_eq!(eff.scope, StorageScope::ProcLocal);
    assert_eq!(eff.key.as_deref(), Some("x"));
}

#[test]
fn classify_set_read_when_no_value() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(registry.facts(), "set", &["x".into()], None, None);
    assert!(cse.reads_any());
    assert!(!cse.writes_any());
}

#[test]
fn classify_incr_is_read_modify_write() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(registry.facts(), "incr", &["i".into()], None, None);
    // incr always reads AND writes (READS_BEFORE_WRITE trait).
    assert!(cse.reads_any());
    assert!(cse.writes_any());
}

#[test]
fn classify_unset_keys_the_variable_not_the_option() {
    crate::install_surfaces();
    // `unset x` destroys `x` — it is a WRITE (destroy) of
    // `x`, never a read, and its key is `x` (not modelled as an assignment).
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(registry.facts(), "unset", &["x".into()], None, None);
    assert!(cse.writes_any());
    assert!(!cse.reads_any(), "unset does not read its target");
    assert_eq!(cse.effects.len(), 1);
    assert_eq!(cse.effects[0].target, SideEffectTarget::Variable);
    assert_eq!(cse.effects[0].key.as_deref(), Some("x"));
}

#[test]
fn classify_unset_skips_leading_options() {
    crate::install_surfaces();
    // `unset -nocomplain x` keys `x`, NOT `-nocomplain`.
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(
        registry.facts(),
        "unset",
        &["-nocomplain".into(), "x".into()],
        None,
        None,
    );
    let keys: Vec<&str> = cse
        .effects
        .iter()
        .filter_map(|e| e.key.as_deref())
        .collect();
    assert_eq!(keys, vec!["x"], "must key the variable, not the option");
}

#[test]
fn classify_unset_keys_every_name() {
    crate::install_surfaces();
    // `unset a b c` destroys all three — not just the first.
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(
        registry.facts(),
        "unset",
        &["a".into(), "b".into(), "c".into()],
        None,
        None,
    );
    let mut keys: Vec<&str> = cse
        .effects
        .iter()
        .filter_map(|e| e.key.as_deref())
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, vec!["a", "b", "c"]);
    assert!(cse.writes_any());
}

#[test]
fn classify_global_scope_variable() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(
        registry.facts(),
        "set",
        &["::foo::bar".into(), "v".into()],
        None,
        None,
    );
    let eff = &cse.effects[0];
    assert_eq!(eff.scope, StorageScope::Namespace);
    assert_eq!(eff.namespace.as_deref(), Some("::foo"));
}

#[test]
fn classify_irules_static_uses_global_connection_side() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(
        registry.facts(),
        "set",
        &["static::counter".into(), "0".into()],
        Some(tcl_dialect::DialectProfile::irules()),
        None,
    );
    let eff = &cse.effects[0];
    assert_eq!(eff.scope, StorageScope::Static);
    assert_eq!(eff.connection_side, ConnectionSide::Global);
}

#[test]
fn classify_irules_proc_local_uses_both_side() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(
        registry.facts(),
        "set",
        &["local".into(), "0".into()],
        Some(tcl_dialect::DialectProfile::irules()),
        None,
    );
    let eff = &cse.effects[0];
    assert_eq!(eff.connection_side, ConnectionSide::Both);
}

#[test]
fn classify_eval_is_dynamic_barrier() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(registry.facts(), "eval", &["script".into()], None, None);
    assert!(cse.dynamic_barrier);
    let (_, w) = cse.to_effect_regions();
    assert!(w.contains(EffectRegion::UNKNOWN_STATE));
}

#[test]
fn classify_proc_is_procedure_definition() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(
        registry.facts(),
        "proc",
        &["foo".into(), "{}".into(), "{}".into()],
        None,
        None,
    );
    let eff = &cse.effects[0];
    assert_eq!(eff.target, SideEffectTarget::ProcDefinition);
    assert!(eff.writes);
    assert_eq!(eff.scope, StorageScope::Namespace);
}

#[test]
fn classify_unknown_command_is_conservative() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(registry.facts(), "__nonexistent", &[], None, None);
    assert!(cse.reads_any());
    assert!(cse.writes_any());
    assert_eq!(cse.effects[0].target, SideEffectTarget::Unknown);
}

#[test]
fn classify_puts_consults_structured_side_effects() {
    crate::install_surfaces();
    // `puts` carries no purity/assign/proc-def trait, so a trait-only
    // classifier falls through to the conservative UNKNOWN write. It resolves
    // via the spec's structured `side_effects` (a `FileIo` write) —
    // impure (`writes_any`) but region-free: `classify_side_effects`
    // for `puts` yields pure=False, regions=(NONE, NONE).
    let registry = CommandRegistry::build_default();
    let cse = classify_side_effects(registry.facts(), "puts", &["hi".into()], None, None);
    assert!(!cse.pure);
    assert!(cse.writes_any());
    assert!(!cse.reads_any());
    assert_eq!(cse.effects[0].target, SideEffectTarget::FileIo);
    // The whole point: no tracked effect region (NONE, not UNKNOWN_STATE).
    let (r, w) = cse.to_effect_regions();
    assert_eq!(r, EffectRegion::NONE);
    assert_eq!(w, EffectRegion::NONE);
}

#[test]
fn external_tk_selection_reads_are_neither_pure_nor_deterministic() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tk").commands();
    let profile = tcl_registry::model::ingress::resolve_environment("tk").analyser_profile();
    for command in ["clipboard", "selection"] {
        let effect = classify_side_effects(
            registry.facts(),
            command,
            &["get".to_owned()],
            Some(profile),
            None,
        );
        assert!(!effect.pure, "{command} get reads mutable external state");
        assert!(
            !effect.deterministic,
            "{command} get can change without any Tcl-side write"
        );
        assert!(
            effect.reads_any(),
            "{command} get must retain its read effect"
        );
        assert!(!effect.writes_any(), "{command} get is not itself a writer");
    }
}

#[test]
fn pure_command_mutator_subcommand_downgrades_purity() {
    crate::install_surfaces();
    // `HTTP::header` states a read+write `HttpHeader` hint and `mutator`
    // subcommands; its getters state a read-only one. No iRules call is pure
    // without source evidence, so the getter reads (HTTP_STATE, NONE) and a
    // mutator (`insert`) reads and writes (HTTP_STATE, HTTP_STATE).
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));

    let getter = classify_side_effects(
        registry.facts(),
        "HTTP::header",
        &["value".into(), "Host".into()],
        Some(tcl_dialect::DialectProfile::irules()),
        None,
    );
    assert!(
        !getter.pure,
        "iRules has no source evidence, so no iRules call is pure (issue #1712)"
    );
    assert_eq!(
        getter.to_effect_regions(),
        (EffectRegion::HTTP_STATE, EffectRegion::NONE),
        "the getter reads header state, no write",
    );

    let insert = classify_side_effects(
        registry.facts(),
        "HTTP::header",
        &["insert".into(), "X-Foo".into(), "y".into()],
        Some(tcl_dialect::DialectProfile::irules()),
        None,
    );
    assert!(
        !insert.pure,
        "HTTP::header insert (mutator subcommand) must not be pure",
    );
    assert_eq!(
        insert.to_effect_regions(),
        (EffectRegion::HTTP_STATE, EffectRegion::HTTP_STATE),
        "header mutation reads + writes header state",
    );
}

#[test]
fn classify_hints_are_dialect_gated() {
    crate::install_surfaces();
    // `log` is irules-only. Under a Tcl dialect its irules `LogIo`
    // hint must NOT apply — the spec doesn't support `tcl8.6`, so the
    // classifier falls back to the conservative UNKNOWN write
    // (dialect-mismatched specs are skipped). With no dialect requested
    // the hint applies.
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    // Dialect-agnostic (interproc path): LogIo, region-free, impure.
    let agnostic = classify_side_effects(registry.facts(), "log", &["hi".into()], None, None);
    assert!(!agnostic.pure);
    assert_eq!(agnostic.effects[0].target, SideEffectTarget::LogIo);
    assert_eq!(
        agnostic.to_effect_regions(),
        (EffectRegion::NONE, EffectRegion::NONE)
    );
    // Under a Tcl dialect the irules spec is gated out → UNKNOWN write.
    let tcl = classify_side_effects(
        registry.facts(),
        "log",
        &["hi".into()],
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        None,
    );
    assert!(!tcl.pure);
    assert_eq!(tcl.effects[0].target, SideEffectTarget::Unknown);
    assert_eq!(
        tcl.to_effect_regions(),
        (EffectRegion::UNKNOWN_STATE, EffectRegion::UNKNOWN_STATE)
    );
}

#[test]
fn callee_summary_http_read_emits_http_header_effect() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let summary = CalleeSummary {
        effect_reads: EffectRegion::HTTP_STATE,
        effect_writes: EffectRegion::NONE,
        pure: false,
    };
    let cse = classify_side_effects(registry.facts(), "doesnt_matter", &[], None, Some(&summary));
    assert!(cse.affects_target(SideEffectTarget::HttpHeader));
    assert!(cse.reads_target(SideEffectTarget::HttpHeader));
    assert!(!cse.writes_target(SideEffectTarget::HttpHeader));
}

#[test]
fn callee_summary_response_commit_sets_write() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let summary = CalleeSummary {
        effect_reads: EffectRegion::NONE,
        effect_writes: EffectRegion::RESPONSE_LIFECYCLE | EffectRegion::HTTP_STATE,
        pure: false,
    };
    let cse = classify_side_effects(registry.facts(), "doesnt_matter", &[], None, Some(&summary));
    assert!(cse.writes_target(SideEffectTarget::ResponseCommit));
}

#[test]
fn callee_summary_pure_bypass_registry() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let summary = CalleeSummary {
        effect_reads: EffectRegion::NONE,
        effect_writes: EffectRegion::NONE,
        pure: true,
    };
    let cse = classify_side_effects(registry.facts(), "doesnt_matter", &[], None, Some(&summary));
    assert!(cse.pure);
    assert!(cse.deterministic);
    assert_eq!(cse.effects, [] as [tcl_model::side_effects::SideEffect; 0]);
}
#[test]
fn static_namespace_effects_share_regions_across_spellings_and_aliases() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let dialect = Some(tcl_dialect::DialectProfile::irules());
    let mut context = tcl_compiler::var_resolve::ResolveContext::default();
    context.known_namespaces.insert("::static".to_owned());
    let target = tcl_compiler::var_resolve::resolve_place(
        "::static::counter",
        &context,
        false,
        registry.facts(),
    );
    context.alias_bindings.insert("linked".to_owned(), target);
    for name in ["static::counter", "::static::counter", "linked"] {
        let effects = classify_side_effects_with_context(
            registry.facts(),
            "set",
            &[name.to_owned(), "1".to_owned()],
            dialect,
            None,
            &context,
        );
        assert_eq!(effects.effects[0].scope, StorageScope::Static);
        assert_eq!(effects.effects[0].key.as_deref(), Some("::static::counter"));
        assert!(
            effects
                .to_effect_regions()
                .1
                .contains(EffectRegion::GLOBAL_STATE)
        );
    }
    let plain = classify_side_effects(
        registry.facts(),
        "set",
        &["::static::counter".to_owned(), "1".to_owned()],
        Some(tcl_dialect::DialectProfile::find("tcl8.6").expect("profile")),
        None,
    );
    assert_eq!(plain.effects[0].scope, StorageScope::Namespace);
}

#[test]
fn special_variable_effects_follow_root_cells_and_aliases() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let profile = Some(tcl_dialect::DialectProfile::find("tcl8.6").expect("profile"));
    let mut context = tcl_compiler::var_resolve::ResolveContext::default();
    context.known_namespaces.insert("::named".to_owned());
    for (name, alias) in [("::auto_path", "search_path"), ("::env", "environment")] {
        let target =
            tcl_compiler::var_resolve::resolve_place(name, &context, false, registry.facts());
        context.alias_bindings.insert(alias, target);
    }
    for (name, expected) in [
        ("::auto_path", true),
        ("search_path", true),
        ("::env(KEY)", true),
        ("environment(KEY)", true),
        ("auto_path", false),
        ("env(KEY)", false),
        ("::named::auto_path", false),
        ("::named::env(KEY)", false),
    ] {
        let effects = classify_side_effects_with_context(
            registry.facts(),
            "set",
            &[name.to_owned(), "value".to_owned()],
            profile,
            None,
            &context,
        );
        assert_eq!(
            effects.writes_target(SideEffectTarget::InterpState),
            expected,
            "{name}"
        );
    }
    let read = classify_side_effects_with_context(
        registry.facts(),
        "set",
        &["search_path".to_owned()],
        profile,
        None,
        &context,
    );
    assert!(!read.writes_target(SideEffectTarget::InterpState));
}

/// A command the document declares classifies from the facts its
/// declaration states — nearest wins — and a declaration stating none
/// classifies exactly as an undeclared command does; every other name is
/// the catalogue's.
///
/// The declarations arrive the way a document states them, through the
/// analyser's one ingestion path (`document_declared_surface`), so the
/// facts classified here are the flags' own: `-pure` states purity, and
/// `-mutator` is `READS_BEFORE_WRITE` beside a variable read and write.
#[test]
fn a_declared_command_classifies_from_its_declaration() {
    use tcl_registry::model::DocumentCommandSurface;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let declared = tcl_compiler::analyser::utils::document_declared_surface(
        "# tcl-lsp: stubs-begin\n\
             # tcl-lsp: stub my_pure {} -pure\n\
             # tcl-lsp: stub my_mut {v:var} -mutator\n\
             # tcl-lsp: stub my_plain {}\n\
             # tcl-lsp: stubs-end\n",
        None,
        "tcl8.6",
    );
    let surface = DocumentCommandSurface::new(registry.facts(), Some(&declared));
    let classify =
        |name: &str, args: &[String]| classify_side_effects_in(&surface, name, args, None, None);

    let pure = classify("my_pure", &[]);
    assert!(pure.pure && pure.deterministic && pure.effects.is_empty());

    let mutator = classify("my_mut", &[]);
    assert!(!mutator.pure);
    assert!(mutator.reads_target(SideEffectTarget::Variable));
    assert!(mutator.writes_target(SideEffectTarget::Variable));
    assert!(
        !mutator.affects_target(SideEffectTarget::Unknown),
        "the stated effect, not the conservative unknown write"
    );

    assert_eq!(
        classify("my_plain", &[]),
        classify_side_effects(registry.facts(), "no_such_command", &[], None, None),
        "a declaration stating no behaviour is as conservative as no declaration"
    );

    let set_args = ["x".to_owned(), "1".to_owned()];
    assert_eq!(
        classify("set", &set_args),
        classify_side_effects(registry.facts(), "set", &set_args, None, None),
        "an undeclared name is the catalogue's"
    );
}

/// A declaration flagged `-extension` starts from the conservative default
/// for native code: a dynamic barrier with an unknown read and write. A
/// stated purity or effect replaces those, because the declaration said
/// what the command does; a stated barrier survives.
#[test]
fn an_extension_declaration_is_a_barrier_until_it_states_its_effects() {
    use tcl_registry::model::DocumentCommandSurface;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let declared = tcl_compiler::analyser::utils::document_declared_surface(
        "# tcl-lsp: stubs-begin\n\
             # tcl-lsp: stub ext_any {} -extension\n\
             # tcl-lsp: stub ext_pure {} -extension -pure\n\
             # tcl-lsp: stub ext_mut {} -extension -mutator\n\
             # tcl-lsp: stub ext_both {} -extension -mutator -barrier\n\
             # tcl-lsp: stub plain {}\n\
             # tcl-lsp: stubs-end\n",
        None,
        "tcl8.6",
    );
    let surface = DocumentCommandSurface::new(registry.facts(), Some(&declared));
    let classify = |name: &str| classify_side_effects_in(&surface, name, &[], None, None);

    let any = classify("ext_any");
    assert!(any.dynamic_barrier && !any.pure);
    assert!(any.reads_target(SideEffectTarget::Unknown));
    assert!(any.writes_target(SideEffectTarget::Unknown));

    let pure = classify("ext_pure");
    assert!(pure.pure && pure.deterministic && pure.effects.is_empty());
    assert!(!pure.dynamic_barrier);

    let mutator = classify("ext_mut");
    assert!(!mutator.dynamic_barrier && !mutator.pure);
    assert!(mutator.writes_target(SideEffectTarget::Variable));
    assert!(!mutator.affects_target(SideEffectTarget::Unknown));

    // `-barrier` is the trait the minifier fences scopes by, not the
    // classifier's `dynamic_barrier`, so it is read off the surface.
    let barrier_trait = |name: &str| {
        surface
            .traits(name)
            .is_some_and(|traits| traits.contains(Traits::CREATES_DYNAMIC_BARRIER))
    };
    assert!(
        barrier_trait("ext_both"),
        "a stated barrier survives a stated effect"
    );
    assert!(
        !barrier_trait("ext_mut"),
        "a stated effect replaces the default's barrier"
    );
    assert!(barrier_trait("ext_any"), "the default is a barrier");

    assert!(
        !classify("plain").dynamic_barrier,
        "without `-extension` a stub that states nothing is no barrier"
    );
}
