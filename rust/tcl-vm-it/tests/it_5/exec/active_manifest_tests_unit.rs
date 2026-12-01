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

//! VM artifact admission and command-currency controls, independent of Tcl oracles.

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

use tcl_runtime_api::PackFactStamp;

use tcl_vm::Vm;

fn vm() -> Vm {
    crate::fixture::core(tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile())
}

fn facts() -> PackFactStamp {
    PackFactStamp {
        pack: "active-manifest-control".into(),
        content_hash: 17,
        vocabulary_version: "2".into(),
        overlay_generation: 29,
        evaluator_revision: 0,
    }
}

#[test]
fn changed_package_floors_pin_and_keep_the_pack_claims() {
    crate::install_surfaces();
    // naming.compiler.active-manifest-revalidation
    // docs/design/analysis/name-resolution-proofs/compiler-active-manifest-revalidation.md
    // Software artifact identity only; no Native provider behavior is asserted.
    let mut vm = vm();
    vm.set_pack_facts(vec![facts()]);

    vm.set_pack_facts(Vec::new());

    vm.set_pack_facts(vec![facts()]);
    let mut changed = vm.runtime_context().clone();
    changed.packages = vec![("active-manifest-package".into(), "1.0".into())];
    vm.pin_context(&changed)
        .expect("genuine changed package floors");
    // The pack stamp is present: this refusal comes from the retained manifest.
    assert!(vm.held_identity().packs.contains(&facts()));
}

#[test]
fn refused_overlay_pin_preserves_the_active_artifact_identity() {
    crate::install_surfaces();
    // naming.compiler.active-manifest-revalidation
    // docs/design/analysis/name-resolution-proofs/compiler-active-manifest-revalidation.md
    // Software artifact identity only; no Native provider behavior is asserted.
    let mut vm = vm();
    vm.set_pack_facts(vec![facts()]);
    let context = vm.runtime_context().clone();
    let identity = vm.held_identity().clone();
    let mut missing = context.clone();
    missing.overlay_generation = 0x0AC7_1327;
    assert!(matches!(
        vm.pin_context(&missing),
        Err(tcl_registry::model::PinError::OverlayMiss(_))
    ));
    assert_eq!(vm.runtime_context(), &context);
    assert_eq!(vm.held_identity(), &identity);
}
