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

//! Moved from `tcl-compiler/src/command_binding/command_reference.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceInvocationBinding;
use tcl_compiler::command_binding::*;
use tcl_names::command::BindingKind;
//
//
//
//

fn at(source: &str) -> SourceInvocationBinding {
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
    );
    bindings.invocation_at_source(
        "set",
        u32::try_from(source.rfind("set checkpoint").unwrap()).unwrap(),
    )
}

fn original_at(
    source: &str,
    offset: usize,
    version: tcl_dialect::TclVersion,
) -> SourceInvocationBinding {
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            ..Default::default()
        },
    );
    bindings.invocation_at_source("", u32::try_from(offset).unwrap())
}

#[test]
fn original_opaque_call_reference_retains_current_allocation_and_bytes() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let source = r"proc p\uD800 {} {}; proc p\uD801 {} {}; p\uD800";
        let point = original_at(source, source.rfind(r"p\uD800").unwrap(), version);
        let reference = point
            .original_evaluated_command_reference()
            .expect("genuine opaque called slot");
        assert_eq!(
            reference.original_slot().unwrap().simple.as_bytes(),
            b"p\xed\xa0\x80"
        );
        assert_eq!(
            reference.original_name_policy(),
            Some(tcl_syntax::naming::NamePolicyProtocol::authored_tcl(
                version
            ))
        );
        assert_eq!(reference.definition().unwrap().allocation().site.offset, 0);
        assert!(reference.slot().is_none());
    }
}

#[test]
fn navigation_retains_called_alias_even_when_terminal_is_absent() {
    crate::install_surfaces();
    let point = at("interp alias {} short {} missing; set checkpoint READY");
    let reference = point.command_reference("short").unwrap();
    assert_eq!(reference.slot(), Some("::short"));
    assert!(reference.original_slot().is_none());
    assert!(reference.is_user_command());
    assert!(!reference.is_direct_definition());
    assert!(matches!(
        reference.binding(),
        SourceCommandReferenceBinding::Direct {
            kind: BindingKind::Alias,
            ..
        }
    ));
    assert!(point.command_reference("missing").is_none());
    let execution = point.lookup_command_word("short");
    assert_ne!(
        execution
            .proved_target()
            .map(|target| target.command.as_str()),
        reference.slot(),
        "missing-target fallback cannot replace the called alias's navigation identity",
    );
}

#[test]
fn navigation_retains_import_origin_and_rename_lifetime() {
    crate::install_surfaces();
    let point = at(
        "namespace eval n {proc target {} {}; namespace export target}; namespace import ::n::target; rename ::n::target ::n::moved; set checkpoint READY",
    );
    let reference = point.command_reference("target").unwrap();
    assert_eq!(reference.slot(), Some("::target"));
    assert!(
        matches!(reference.binding(), SourceCommandReferenceBinding::Imported { origin, kind: BindingKind::Proc } if origin.origin == "::n::target")
    );
    assert!(point.command_reference("::n::target").is_none());
    assert_eq!(
        point.command_reference("::n::moved").unwrap().slot(),
        Some("::n::moved")
    );
    let deleted = at(
        "namespace eval n {proc target {} {}; namespace export target}; namespace import ::n::target; rename ::n::target {}; set checkpoint READY",
    );
    assert!(deleted.command_reference("target").is_none());
}

#[test]
fn navigation_keeps_current_definition_separate_from_surviving_token() {
    crate::install_surfaces();
    let source = "proc p {} {return FIRST}; proc p {x} {return SECOND}; set checkpoint READY";
    let reference = at(source).command_reference("p").unwrap();
    let SourceCommandReferenceBinding::Direct { identity, .. } = reference.binding() else {
        panic!("direct procedure slot expected");
    };
    let allocation = reference.definition().unwrap().allocation();
    assert_eq!(
        allocation.site.offset as usize,
        source.find("proc p {x}").unwrap()
    );
    assert_ne!(identity.allocation.as_ref(), Some(allocation));
    assert!(reference.is_direct_definition());
}

#[test]
fn navigation_does_not_treat_instance_allocations_as_class_definitions() {
    crate::install_surfaces();
    let source = "oo::class create C {}; C create instance; set checkpoint READY";
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
        context.commands().facts(),
    );
    let point = bindings.invocation_at_source(
        "set",
        u32::try_from(source.rfind("set checkpoint").unwrap()).unwrap(),
    );
    assert!(point.command_reference("C").unwrap().is_direct_definition());
    let instance = point.command_reference("instance").unwrap();
    assert!(instance.is_user_command());
    assert!(instance.definition().is_none());
    assert!(!instance.is_direct_definition());
}

#[test]
fn navigation_treats_evaluated_command_bytes_as_names() {
    crate::install_surfaces();
    let point =
        at("proc {$target} {} {}; proc {has space} {} {}; proc {} {} {}; set checkpoint READY");
    for (word, slot) in [
        ("$target", "::$target"),
        ("has space", "::has space"),
        ("", "::"),
    ] {
        assert_eq!(point.command_reference(word).unwrap().slot(), Some(slot));
    }
}

#[test]
fn original_alias_reference_owns_post_argument_target_and_captured_prefix() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let source = "proc first args {}; proc second args {}; interp alias {} alias {} first PREFIX; alias; alias [interp alias {} alias {} second]";
        let before_offset = source.find("; alias;").unwrap() + 2;
        let after_offset = source.find("alias [").unwrap();
        let before = original_at(source, before_offset, version);
        let before_reference = before
            .original_evaluated_command_reference()
            .expect("original alias before replacement");
        let prefix = before
            .original_alias_target_for_reference(&before_reference)
            .expect("same-point alias recipe");
        assert_eq!(prefix.name_input().bytes(), b"first");
        let after = original_at(source, after_offset, version);
        let after_reference = after
            .original_evaluated_command_reference()
            .expect("post-argv replacement alias");
        let replacement = after
            .original_alias_target_for_reference(&after_reference)
            .expect("current alias recipe");
        assert_eq!(replacement.name_input().bytes(), b"second");
        assert_eq!(replacement.arguments(), []);
        assert_ne!(
            before_reference.called_implementation_allocation(),
            after_reference.called_implementation_allocation()
        );
        assert!(
            after
                .original_alias_target_for_reference(&before_reference)
                .is_none()
        );
    }
}

#[test]
fn navigation_does_not_search_unrelated_tails_or_unknown_paths() {
    crate::install_surfaces();
    let point = at("namespace eval unrelated {proc target {} {}}; set checkpoint READY");
    assert!(point.command_reference("target").is_none());
    let unknown = point.clone();
    assert!(unknown.command_reference("target").is_none());
    assert_eq!(
        unknown
            .command_reference("::unrelated::target")
            .unwrap()
            .slot(),
        Some("::unrelated::target")
    );
}

#[test]
fn indirect_alias_reference_keeps_the_new_called_slot_after_class_rename() {
    crate::install_surfaces();
    let source = "oo::class create C {}; rename C savedClass; interp alias {} C {} list ALIAS; set ns ::; ${ns}C";
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::for_profile(context.commands().profile()),
        context.commands().facts(),
    );
    let offset = u32::try_from(source.find("${ns}C").unwrap()).unwrap();
    let point = bindings.invocation_at_source("::C", offset);
    let reference = point.command_reference("::C");
    let reference = reference.unwrap();
    assert!(reference.definition().is_none());
    assert!(reference.linked_definition().is_none());
}
