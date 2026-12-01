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

//! Execute captured array teardown phases without choosing a portable member order.

use super::{
    Arc, ModuleCommandBindings, SourceCommandBindings, SourceExecutionContext, SourceOutcomes,
};
use crate::array_destruction::ArrayDestruction;
use tcl_registry::TraceOperation;

impl SourceCommandBindings {
    pub(super) fn walk_staged_array_destruction(
        &mut self,
        site: u32,
        name: &str,
        plan: &ArrayDestruction,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        let mut outcomes = self.walk_selected_variable_observers(
            (site, &plan.original, Some(name), TraceOperation::Unset),
            &plan.root_callbacks,
            state,
            context,
        );
        let Some(after_root) = outcomes.normal.take() else {
            finish_all(&mut outcomes, plan);
            outcomes.publish(state);
            return outcomes;
        };
        for order in member_orders(plan.members.len()) {
            *state = (*after_root).clone();
            let mut branch = SourceOutcomes::normal(state);
            for index in order {
                let Some(continuing) = branch.normal.take() else {
                    break;
                };
                *state = *continuing;
                let member = &plan.members[index];
                // Earlier root/member callbacks may mutate this old member's
                // registrations through an existing direct alias. Capture the
                // list at this member's retirement, using its original receipt.
                let callbacks = state.source_variables.variable_observers_on_cell(
                    &member.receiver,
                    TraceOperation::Unset,
                    context.registry,
                );
                Arc::make_mut(&mut state.source_variables).retire_array_member(
                    &member.receiver,
                    site,
                    context.registry,
                );
                let delivered = self.walk_selected_variable_observers(
                    (site, &member.receiver, Some(name), TraceOperation::Unset),
                    &callbacks,
                    state,
                    context,
                );
                branch.join(&delivered);
            }
            finish_all(&mut branch, plan);
            outcomes.join(&branch);
        }
        finish_all(&mut outcomes, plan);
        outcomes.publish(state);
        outcomes
    }
}

fn finish_all(outcomes: &mut SourceOutcomes, plan: &ArrayDestruction) {
    if let Some(normal) = &mut outcomes.normal {
        Arc::make_mut(&mut normal.source_variables).finish_array_destruction(&plan.retained);
    }
    for (_, state) in &mut outcomes.abrupt {
        Arc::make_mut(&mut state.source_variables).finish_array_destruction(&plan.retained);
    }
}

/// The physical owner bounded the complete inventory to four members. Enumerate
/// every order rather than letting map order become a native execution proof.
fn member_orders(count: usize) -> Vec<Vec<usize>> {
    fn extend(count: usize, prefix: &mut Vec<usize>, orders: &mut Vec<Vec<usize>>) {
        if prefix.len() == count {
            orders.push(prefix.clone());
            return;
        }
        for index in 0..count {
            if !prefix.contains(&index) {
                prefix.push(index);
                extend(count, prefix, orders);
                prefix.pop();
            }
        }
    }
    let mut orders = Vec::new();
    extend(count, &mut Vec::new(), &mut orders);
    orders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_order_inventory_contains_every_order_and_no_duplicates() {
        let orders = member_orders(4);
        assert_eq!(orders.len(), 24);
        let unique = orders.iter().collect::<std::collections::HashSet<_>>();
        assert_eq!(unique.len(), 24);
        for mut order in orders {
            order.sort_unstable();
            assert_eq!(order, vec![0, 1, 2, 3]);
        }
    }
}
