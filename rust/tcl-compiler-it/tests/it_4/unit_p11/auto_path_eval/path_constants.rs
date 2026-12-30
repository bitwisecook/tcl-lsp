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

//! Moved from `tcl-unit/src/auto_path_eval/path_constants.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::auto_path_eval::*;
use tcl_dialect::DialectProfile;
use tcl_syntax::naming::NamePolicyProtocol;

fn profile(name: &str) -> &'static DialectProfile {
    tcl_registry::model::ingress::resolve_environment(name).analyser_profile()
}
fn view(source: &str, name: &str) -> FoldedPathConstants {
    fold_constant_assignments(&constant_path_assignments(source, profile(name)), None)
}

#[test]
fn original_native_scope_names_keep_six_engine_colon_and_home_rules() {
    crate::install_surfaces();
    // Native proof naming.namespace.scope-repeated-colon-home:
    // docs/design/analysis/name-resolution-proofs/namespace-scope-repeated-colon-home.md
    // Native proof naming.variable.scope-repeated-colon-written-key:
    // docs/design/analysis/name-resolution-proofs/variable-scope-repeated-colon-written-key.md
    let source = include_str!(
        "../../../../../tcl-unit/tests/data/native_path_constant_scopes/colon-home.tcl"
    );
    let raw = include_str!(
        "../../../../../tcl-unit/tests/data/native_path_constant_scopes/raw-qualified-key.tcl"
    );
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let constants = view(source, engine);
        let at = u32::try_from(source.len() - 1).unwrap();
        assert_eq!(
            constants.lookup_at("::a:::b::dir", at).as_deref(),
            Some("/LIB"),
            "{engine}"
        );
        assert_eq!(
            constants.lookup_at("::a::b::dir", at).is_some(),
            engine != "jim",
            "{engine}"
        );
        let constants = view(raw, engine);
        let at = u32::try_from(raw.len() - 1).unwrap();
        assert_eq!(
            constants.lookup_at("a:::raw", at).as_deref(),
            Some("/ONE"),
            "{engine}"
        );
        assert_eq!(
            constants.lookup_at("a::raw", at).is_some(),
            engine != "jim",
            "{engine}"
        );
    }
}

#[test]
fn original_native_jim_qualified_variable_at_root_writes_only_local_tail() {
    crate::install_surfaces();
    // Native proof naming.variable.scope-root-qualified-declaration:
    // docs/design/analysis/name-resolution-proofs/variable-scope-root-qualified-declaration.md
    let source = include_str!(
        "../../../../../tcl-unit/tests/data/native_path_constant_scopes/root-qualified-variable.tcl"
    );
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let constants = view(source, engine);
        let at = u32::try_from(source.len() - 1).unwrap();
        assert_eq!(
            constants.lookup_at("x", at).as_deref(),
            (engine == "jim").then_some("/TOP"),
            "{engine}"
        );
        assert_eq!(
            constants.lookup_at("::a::x", at).as_deref(),
            (engine != "jim").then_some("/TOP"),
            "{engine}"
        );
    }
}

#[test]
fn original_native_root_namespace_activation_does_not_export_jim_locals() {
    crate::install_surfaces();
    // Native proof naming.variable.scope-root-namespace-activation:
    // docs/design/analysis/name-resolution-proofs/variable-scope-root-namespace-activation.md
    let source = include_str!(
        "../../../../../tcl-unit/tests/data/native_path_constant_scopes/root-activation.tcl"
    );
    let inside = u32::try_from(source.find("puts \"in:").unwrap()).unwrap();
    let outside = u32::try_from(source.find("puts \"out:").unwrap()).unwrap();
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let constants = view(source, engine);
        assert_eq!(
            constants.lookup_at("ephemeral", inside).as_deref(),
            Some("/LOCAL"),
            "{engine}"
        );
        assert_eq!(
            constants.lookup_at("ephemeral", outside).is_some(),
            engine != "jim",
            "{engine}"
        );
        assert_eq!(
            constants.exported().contains_key("ephemeral"),
            engine != "jim",
            "{engine}"
        );
    }
}

#[test]
fn namespace_read_sites_retain_c8_c9_and_jim_receiver_channels() {
    crate::install_surfaces();
    // Native proof naming.variable.scope-namespace-local-and-linked-publication:
    // docs/design/analysis/name-resolution-proofs/variable-scope-namespace-local-and-linked-publication.md
    let source = include_str!(
        "../../../../../tcl-unit/tests/data/native_path_constant_scopes/local-and-linked.tcl"
    );
    let inside = u32::try_from(source.find("puts \"local:").unwrap()).unwrap();
    let outside = u32::try_from(source.find("puts \"global:").unwrap()).unwrap();
    // The native C8 source writes the same global twice; the static
    // single-assignment abstraction withdraws both reads rather than
    // choosing one of those values.
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6"] {
        let constants = view(source, engine);
        assert_eq!(constants.lookup_at("dir", inside), None, "{engine}");
        assert_eq!(constants.lookup_at("dir", outside), None, "{engine}");
    }
    for engine in ["tcl9.0", "tcl9.1", "jim"] {
        let constants = view(source, engine);
        assert_eq!(
            constants.lookup_at("dir", inside).as_deref(),
            Some("/LOCAL"),
            "{engine}"
        );
        assert_eq!(
            constants.lookup_at("dir", outside).as_deref(),
            Some("/GLOBAL"),
            "{engine}"
        );
        assert_eq!(
            constants.lookup_at("::N::dir", outside).is_some(),
            engine != "jim",
            "{engine}"
        );
    }
}

#[test]
fn imported_namespace_prefix_survives_only_before_an_alias_barrier() {
    crate::install_surfaces();
    for engine in ["tcl8.6", "tcl9.0"] {
        let profile = profile(engine);
        let imports = fold_constant_assignments(
            &constant_path_assignments("set ::n::x /N; set ::x /ROOT", profile),
            None,
        );
        let source = "namespace eval n {set saved $x}; upvar 1 other lost";
        let constants = fold_constant_assignments_with_imports(
            &constant_path_assignments(source, profile),
            None,
            &imports,
        );
        let before = u32::try_from(source.find("set saved").unwrap()).unwrap();
        assert_eq!(
            constants.lookup_at("x", before).as_deref(),
            Some("/N"),
            "{engine}"
        );
        assert_eq!(
            constants.lookup_at("x", u32::try_from(source.len()).unwrap()),
            None,
            "{engine}"
        );
        assert!(constants.is_empty(), "{engine}");
        assert!(constants.exported().is_empty(), "{engine}");
        assert!(!constants.contains_key("::n::x"), "{engine}");
    }
}

#[test]
fn typed_empty_prefix_and_agreement_never_erase_naming_issuer() {
    crate::install_surfaces();
    let c = constant_path_assignments("set dir /C", profile("tcl8.6"));
    let jim = constant_path_assignments("set dir /J", profile("jim"));
    assert!(c.before(0).is_empty());
    assert_eq!(c.before(0).naming_policy(), c.naming_policy());
    assert_ne!(c.before(0), jim.before(0));
    let mut batches = c.before(0);
    batches.append(c.clone());
    assert_eq!(batches, c);
    batches.append(jim.clone());
    assert_eq!(batches.naming_policy(), None);
    let c = fold_constant_assignments(&c, None);
    let jim = fold_constant_assignments(&jim, None);
    assert_eq!(
        FoldedPathConstants::agreement(&[c.clone(), jim.clone()]).naming_policy(),
        None
    );
    assert!(
        fold_constant_assignments_with_imports(
            &constant_path_assignments("set other /X", profile("jim")),
            None,
            &c
        )
        .is_empty()
    );
    assert!(FoldedPathConstants::agreement(&[jim.clone(), jim]).contains_key("dir"));
}

#[test]
fn original_jim_scope_intervals_do_not_join_equal_namespace_activations() {
    crate::install_surfaces();
    let source = "namespace eval N {set dir /FIRST; source $dir/a.tcl}; namespace eval N {source $dir/b.tcl}";
    let constants = view(source, "jim");
    let first = u32::try_from(source.find("source").unwrap()).unwrap();
    let second = u32::try_from(source.rfind("source").unwrap()).unwrap();
    assert_eq!(constants.lookup_at("dir", first).as_deref(), Some("/FIRST"));
    assert_eq!(constants.lookup_at("dir", second), None);
    assert!(constants.exported().is_empty());
}

#[test]
fn unknown_f5_provider_and_dynamic_scope_changes_withdraw_path_facts() {
    crate::install_surfaces();
    let f5 = constant_path_assignments("set dir /F5", profile("f5-irules"));
    assert_eq!(f5.naming_policy(), None);
    assert!(fold_constant_assignments(&f5, None).is_empty());
    for source in [
        "set dir /OLD; namespace eval $ns {set dir /NEW}; source $dir/a.tcl",
        "set dir /OLD; upvar 0 other dir; source $dir/a.tcl",
        "set dir /OLD; $operation; source $dir/a.tcl",
    ] {
        let constants = view(source, "tcl8.6");
        assert_eq!(
            constants.lookup_at(
                "dir",
                u32::try_from(source.rfind("source").unwrap()).unwrap()
            ),
            None,
            "{source}"
        );
        assert!(constants.exported().is_empty(), "{source}");
    }
}
#[test]
fn original_site_lookup_never_borrows_a_later_write_or_unmodelled_body_scope() {
    crate::install_surfaces();
    let source = "source $dir/early.tcl; set dir /AFTER; proc p {} {source $dir/local.tcl}; source $dir/late.tcl";
    let constants = view(source, "tcl8.6");
    assert_eq!(constants.lookup_at("dir", 0), None);
    assert_eq!(
        constants.lookup_at(
            "dir",
            u32::try_from(source.find("source $dir/local").unwrap()).unwrap()
        ),
        None
    );
    assert_eq!(
        constants
            .lookup_at(
                "dir",
                u32::try_from(source.rfind("source").unwrap()).unwrap()
            )
            .as_deref(),
        Some("/AFTER")
    );
}

#[test]
fn explicit_f5_naming_provider_is_separate_from_default_unknown_inventory() {
    crate::install_surfaces();
    let profile = profile("f5-irules");
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(
        "set dir /AUTHORED",
        0,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    );
    assert_eq!(
        constant_path_assignments_from_commands(&commands, profile).naming_policy(),
        None
    );
    let provider = NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_4);
    let inventory =
        constant_path_assignments_with_naming_policy(&commands, profile, Some(provider), None);
    assert_eq!(inventory.naming_policy(), Some(provider));
    assert_eq!(
        fold_constant_assignments(&inventory, None)
            .get("dir")
            .map(String::as_str),
        Some("/AUTHORED")
    );
    let wrong = constant_path_assignments_with_naming_policy(
        &commands,
        profile,
        Some(NamePolicyProtocol::authored_jim084()),
        None,
    );
    assert_eq!(wrong.naming_policy(), None);
}

/// In Tcl 8, `set d` in a namespace body writes `::d` if there is one and
/// `::x::d` otherwise. `$d` in the same body reads the one it wrote.
#[test]
fn an_unsettled_namespace_write_keeps_its_value_in_its_own_body() {
    crate::install_surfaces();
    let read_at = |source: &str, name: &str| {
        let at = u32::try_from(source.find("puts").unwrap()).unwrap();
        view(source, "tcl8.6").lookup_at(name, at)
    };
    let written = "namespace eval ::x { set d /LIB; puts $d }";
    assert_eq!(read_at(written, "d").as_deref(), Some("/LIB"));
    for (source, name) in [
        (written, "::x::d"),
        (written, "::d"),
        ("namespace eval ::x { set d /LIB }; puts $d", "d"),
        (
            "namespace eval ::x { set d /LIB }; namespace eval ::x { puts $d }",
            "d",
        ),
        (
            "namespace eval ::x { set d /ONE; set d /TWO; puts $d }",
            "d",
        ),
        (
            "namespace eval ::x { set d /ONE; set ::x::d /TWO; puts $d }",
            "d",
        ),
        (
            "namespace eval ::x { set d /ONE; set ::d /TWO; puts $d }",
            "d",
        ),
        ("namespace eval ::x { set d /ONE; unset d; puts $d }", "d"),
    ] {
        assert_eq!(read_at(source, name), None, "{source}: {name}");
    }
}
