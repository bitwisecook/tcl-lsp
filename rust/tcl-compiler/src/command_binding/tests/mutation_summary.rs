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

//! The module mutation summary: frame opacity, trust snapshots and procedure-binding trust.

use super::*;

/// The snapshot is the per-procedure lattice memo's trust fact, so every
/// field of the summary must survive the round trip and take part in the
/// key: a memo taken under one binding state must never answer for
/// another. The literal names every field, so a field added to the
/// summary fails to compile here until it is carried.
#[test]
fn opaque_namespace_imports_preserve_empty_command_tails() {
    // naming.analysis.constructed-key-consumer-projections
    // docs/design/analysis/name-resolution-proofs/constructed-key-consumer-projections.md
    let mutations = ModuleCommandMutations {
        opaque_namespaces: ["::ns".to_owned()].into_iter().collect(),
        ..ModuleCommandMutations::default()
    };
    for name in ["ns::", "::ns::", "::ns::::", "::ns::ordinary"] {
        assert!(!mutations.trusts_proc_binding(name), "{name}");
    }
    assert!(mutations.trusts_proc_binding("::ns"));
    assert!(mutations.trusts_proc_binding("::other::"));
}

#[test]
fn the_trust_snapshot_round_trips_every_mutation_field() {
    let every = ModuleCommandMutations {
        names: std::iter::once("llength".to_owned()).collect(),
        rebound: std::iter::once("p".to_owned()).collect(),
        dynamic: true,
        rebinding_subjects: RebindingSubjects::SomeUnnameable,
        runtime_selected_frames: true,
        resolution_changed: true,
        opaque_namespaces: std::iter::once("::ns".to_owned()).collect(),
        precision_written: PrecisionWrites::MayBeWritten,
    };
    assert_eq!(every.snapshot().to_mutations(), every);
    let base = ModuleCommandMutations::default();
    let one_field: [ModuleCommandMutations; 8] = [
        ModuleCommandMutations {
            names: every.names.clone(),
            ..base.clone()
        },
        ModuleCommandMutations {
            rebound: every.rebound.clone(),
            ..base.clone()
        },
        ModuleCommandMutations {
            dynamic: true,
            ..base.clone()
        },
        ModuleCommandMutations {
            rebinding_subjects: RebindingSubjects::SomeUnnameable,
            ..base.clone()
        },
        ModuleCommandMutations {
            runtime_selected_frames: true,
            ..base.clone()
        },
        ModuleCommandMutations {
            resolution_changed: true,
            ..base.clone()
        },
        ModuleCommandMutations {
            opaque_namespaces: every.opaque_namespaces.clone(),
            ..base.clone()
        },
        ModuleCommandMutations {
            precision_written: PrecisionWrites::MayBeWritten,
            ..base.clone()
        },
    ];
    for m in &one_field {
        assert_eq!(&m.snapshot().to_mutations(), m);
        assert_ne!(m.snapshot(), base.snapshot(), "{m:?} is part of the key");
    }

    // A scanned summary answers both trust stances alike from the
    // snapshot: `rename $a {}` names no subject, so no builtin is
    // claimable (#2168), and an unknown head raises only the top.
    let reg = CommandRegistry::build_default();
    for src in [
        "set a llength\nrename $a {}\n",
        "someUnknownLibraryCall x\n",
        "proc llength {l} { return 99 }\n",
    ] {
        let cu = CompilationUnit::build_for(src, &reg, false);
        let scanned = scan_module_command_mutations(&cu.ir_module, &reg);
        let restored = scanned.snapshot().to_mutations();
        assert_eq!(restored, scanned, "{src:?}");
        for name in ["llength", "list", "set"] {
            assert_eq!(
                restored.observed_binding_is_the_builtin(name),
                scanned.observed_binding_is_the_builtin(name),
                "{src:?} {name}"
            );
            assert_eq!(
                restored.trusts(name),
                scanned.trusts(name),
                "{src:?} {name}"
            );
        }
    }
}

#[test]
fn independently_analysed_summaries_are_semantically_equal() {
    let (cu, reg) = analyse("interp alias {} e {} expr\ne {1 + 1}");
    let first = ModuleCommandBindings::analyse(&cu.ir_module, &reg);
    let second = ModuleCommandBindings::analyse(&cu.ir_module, &reg);

    assert!(!Arc::ptr_eq(&first.bindings, &second.bindings));
    assert!(!Arc::ptr_eq(
        &first.root_boundary_bindings,
        &second.root_boundary_bindings
    ));
    assert_eq!(first, second);
    assert!(
        !first.same_state(&second),
        "the analysis-local fast path deliberately requires one shared baseline Arc"
    );
}

#[test]
fn rebound_candidates_include_relative_qualified_names() {
    // naming.analysis.constructed-key-consumer-projections
    // docs/design/analysis/name-resolution-proofs/constructed-key-consumer-projections.md
    let namespace = crate::ir::ExecutionNamespace::exact("::ns");
    for (written, expected) in [
        ("inner::p", vec!["::inner::p", "::ns::inner::p"]),
        ("p", vec!["::ns::p", "::p"]),
        ("::inner::p", vec!["::inner::p"]),
    ] {
        let mut bindings = ModuleCommandBindings::default();
        bindings.record_proc_rebound_candidates(written, &namespace);
        assert_eq!(
            bindings.proc_rebound_names,
            expected.into_iter().map(String::from).collect()
        );
        assert!(bindings.bindings.is_empty());
    }
}
