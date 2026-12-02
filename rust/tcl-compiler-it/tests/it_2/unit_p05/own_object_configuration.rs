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

//! Moved from `tcl-compiler/src/command_binding/own_object_configuration.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

fn analyse(source: &str, dialect: &str) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn original_own_object_entries_keep_allocation_and_counted_names_separate() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-own-object-method-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-own-object-method-transfer.md
    let source = r"oo::class create C {method shared {} {}}; C create d; C create e; oo::objdefine d {method shared {} {}; method p\uD800 {} {}; method p\uD801 {} {}}; d shared; d p\uD800; d p\uD801; e shared";
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let bindings = analyse(source, dialect);
        let mut declarations = Vec::new();
        for (selector, expected) in [
            ("shared", b"shared".as_slice()),
            (r"p\uD800", b"p\xed\xa0\x80".as_slice()),
            (r"p\uD801", b"p\xed\xa0\x81".as_slice()),
        ] {
            let offset = u32::try_from(source.rfind(&format!("d {selector}")).unwrap()).unwrap();
            let binding = bindings.invocation_at_source("d", offset);
            let proof = binding.named_object_instance_at_dispatch().expect(dialect);
            let (_, entry, _) = binding.named_object_receiver_method_entry().expect(dialect);
            assert_eq!(
                entry.declaring_object(),
                Some(proof.allocation()),
                "{dialect}: {selector}"
            );
            assert!(entry.declaring_class().is_none());
            assert_eq!(entry.original_name_input().bytes(), expected);
            assert_eq!(
                binding
                    .own_object_method_entries_at_dispatch()
                    .unwrap()
                    .1
                    .len(),
                3
            );
            declarations.push(entry.declaration().clone());
        }
        assert_ne!(declarations[1], declarations[2]);
        let offset = u32::try_from(source.rfind("e shared").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("e", offset);
        let (_, entry, _) = binding.named_object_receiver_method_entry().expect(dialect);
        assert!(entry.declaring_object().is_none());
        assert!(entry.declaring_class().is_some());
    }
}

#[test]
fn original_own_object_unknown_or_changed_workers_withdraw_entries() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-own-object-method-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-own-object-method-transfer.md
    for configuration in [
        "unrepresentedOperation",
        "class Other",
        "mixin Other",
        "filter guard",
        "method own {a b c d} {unrepresentedBody}; unrepresentedOperation",
    ] {
        let source = format!(
            "oo::class create C {{}}; C create d; oo::objdefine d {{{configuration}}}; d own"
        );
        let bindings = analyse(&source, "tcl8.6");
        let binding = bindings
            .invocation_at_source("d", u32::try_from(source.rfind("d own").unwrap()).unwrap());
        assert!(
            binding.named_object_receiver_method_entry().is_none(),
            "{configuration}"
        );
        assert!(
            binding.own_object_method_entries_at_dispatch().is_none(),
            "{configuration}"
        );
    }
    let source = "oo::class create C {}; C create d; rename ::oo::objdefine::method ::oldWorker; proc ::oo::objdefine::method args {}; oo::objdefine d {method own {} {}}; d own";
    let bindings = analyse(source, "tcl8.6");
    let binding =
        bindings.invocation_at_source("d", u32::try_from(source.rfind("d own").unwrap()).unwrap());
    assert!(binding.named_object_receiver_method_entry().is_none());
}

#[test]
fn original_own_object_replacement_retires_prior_captured_prefix() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-own-object-method-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-own-object-method-transfer.md
    for (configuration, expected) in [("", 1), ("oo::objdefine d {method shared {} {}};", 0)] {
        let source = format!(
            "oo::class create C {{method shared {{}} {{}}}}; C create d; set callback [list d shared]; {configuration} after 0 $callback"
        );
        let bindings = analyse(&source, "tcl8.6");
        let binding = bindings.invocation_at_source(
            "after",
            u32::try_from(source.rfind("after 0").unwrap()).unwrap(),
        );
        assert_eq!(
            binding.captured_method_prefix_arguments().count(),
            expected,
            "{configuration}"
        );
    }
}

#[test]
fn original_own_object_inline_member_installs_the_script_layout_entry() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-own-object-method-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-own-object-method-transfer.md
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let installed = [
            r"oo::objdefine d {method p\uD800 {a} {return $a}}",
            r"oo::objdefine d method p\uD800 {a} {return $a}",
        ]
        .map(|definition| {
            let source = format!(
                r"oo::class create C {{method shared {{}} {{}}}}; C create d; {definition}; d p\uD800 1"
            );
            let bindings = analyse(&source, dialect);
            let offset = u32::try_from(source.rfind(r"d p\uD800").unwrap()).unwrap();
            let binding = bindings.invocation_at_source("d", offset);
            let proof = binding.named_object_instance_at_dispatch().expect(dialect);
            let (_, entry, _) = binding
                .named_object_receiver_method_entry()
                .expect(&source);
            assert_eq!(entry.declaring_object(), Some(proof.allocation()), "{source}");
            assert!(entry.declaring_class().is_none(), "{source}");
            let (_, entries) = binding
                .own_object_method_entries_at_dispatch()
                .expect(&source);
            assert_eq!(entries.len(), 1, "{source}");
            let member = u32::try_from(source.find(r"method p\uD800").unwrap()).unwrap();
            assert_eq!(entry.declaration().offset, member, "{source}");
            let name = entry.name_source().span;
            assert_eq!(name.start(), member + 7, "{source}");
            (
                entry.original_name_input().bytes().to_vec(),
                entry.receiver(),
                entry.is_exported(),
                entry.formals().to_vec(),
                entry.body().text.bytes().to_vec(),
                name.end() - member,
            )
        });
        assert_eq!(installed[0], installed[1], "{dialect}");
        assert_eq!(installed[0].0, b"p\xed\xa0\x80", "{dialect}");
        assert_eq!(installed[0].4, b"return $a", "{dialect}");
    }
    for definition in [
        "oo::objdefine d $m p {} {}",
        "oo::objdefine d method [list p] {} {}",
        "oo::objdefine d method \"p$m\" {} {}",
        "oo::objdefine d {*}{method p {} {}}",
        "oo::objdefine d method p {} {} extra",
        "oo::objdefine d forward p ::list",
        "rename ::oo::objdefine::method ::oldWorker; proc ::oo::objdefine::method args {}; oo::objdefine d method p {} {}",
    ] {
        let source = format!(
            "oo::class create C {{method shared {{}} {{}}}}; C create d; set m method; {definition}; d p"
        );
        let bindings = analyse(&source, "tcl8.6");
        let offset = u32::try_from(source.rfind("d p").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("d", offset);
        assert!(
            binding.named_object_receiver_method_entry().is_none(),
            "{definition}"
        );
        assert!(
            binding.own_object_method_entries_at_dispatch().is_none(),
            "{definition}"
        );
    }
}

#[test]
fn original_own_object_readonly_target_retains_no_generated_name() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-own-object-method-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-own-object-method-transfer.md
    let source = r"oo::class create C {}; set object [C new]; oo::objdefine $object {method own\uD800 {} {}}; $object own\uD800";
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let bindings = analyse(source, dialect);
        let offset = u32::try_from(source.rfind("$object own").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("", offset);
        let (proof, entries) = binding
            .own_object_method_entries_at_dispatch()
            .expect(dialect);
        let entry = entries.values().next().unwrap();
        assert_eq!(entry.declaring_object(), Some(proof.allocation()));
        assert_eq!(entry.original_name_input().bytes(), b"own\xed\xa0\x80");
    }
}

#[test]
fn original_own_object_body_does_not_borrow_class_instance_variables() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-own-object-method-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-own-object-method-transfer.md
    let source = "oo::class create C {variable x; method base {} {}}; C create d; oo::objdefine d {method own {} {::info exists x}}; d own";
    let bindings = analyse(source, "tcl8.6");
    let binding = bindings.invocation_at_source(
        "::info",
        u32::try_from(source.find("::info exists x").unwrap()).unwrap(),
    );
    assert!(!binding.variable_context.instance_vars.contains("x"));
}
