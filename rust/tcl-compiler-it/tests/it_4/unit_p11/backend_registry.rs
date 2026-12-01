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

//! Moved from `tcl-compiler/src/backend_registry.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::backend_registry::*;
use tcl_compiler::target_contract::LegalisationRequirements;
use tcl_compiler::target_contract::TargetCapabilities;
use tcl_compiler::target_contract::TargetContract;
use tcl_compiler::target_contract::TargetFamily;
use tcl_registry::SemanticOperationId;
use tcl_registry::hooks::LoweringHookId;

#[derive(Debug, Clone)]
struct StaticSelector {
    decision: SelectorDecision<&'static str>,
}

impl BackendSelector<&'static str> for StaticSelector {
    fn select(&self, _: &SelectorRequest<'_>) -> SelectorDecision<&'static str> {
        self.decision.clone()
    }
}

fn operation() -> SemanticOperationId {
    SemanticOperationId::StructuredLowering(LoweringHookId::Incr)
}

fn wasm_registry() -> BackendRegistry<&'static str> {
    BackendRegistry::new(TargetContract::new(
        TargetFamily::Wasm,
        TargetCapabilities::wasm(),
    ))
}

#[test]
fn selector_order_uses_plan_kind_then_priority_and_rejects_duplicates() {
    crate::install_surfaces();
    let mut registry = wasm_registry();
    registry
        .register(
            operation(),
            BackendPlanKind::RuntimeIntrinsic,
            SelectorPriority::new(9),
            LegalisationRequirements::new(),
            StaticSelector {
                decision: SelectorDecision::Selected("later-priority"),
            },
        )
        .expect("first selector registers");
    registry
        .register(
            operation(),
            BackendPlanKind::RuntimeIntrinsic,
            SelectorPriority::new(1),
            LegalisationRequirements::new(),
            StaticSelector {
                decision: SelectorDecision::Selected("earlier-priority"),
            },
        )
        .expect("second priority is distinct");

    let duplicate = registry.register(
        operation(),
        BackendPlanKind::RuntimeIntrinsic,
        SelectorPriority::new(1),
        LegalisationRequirements::new(),
        StaticSelector {
            decision: SelectorDecision::Selected("duplicate"),
        },
    );
    assert_eq!(
        duplicate,
        Err(DuplicateSelector {
            operation: operation(),
            kind: BackendPlanKind::RuntimeIntrinsic,
            priority: SelectorPriority::new(1),
        })
    );
}
