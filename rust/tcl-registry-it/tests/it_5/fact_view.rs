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

//! The fact view's contract (plan item 480): a view answers what the
//! registry it adapts answers, and every hook takes the one dispatch route.

use tcl_registry::default_registry;
use tcl_registry::facts::HookDispatch;
use tcl_registry::pack_hooks::{self, HookAnswer, HookCall, HookFamily, HookInputs};

#[test]
fn a_view_selects_the_commands_its_registry_selects() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl9.0", "f5-irules"] {
        let profile = tcl_dialect::DialectProfile::find(dialect).expect("a shipped dialect");
        let registry = default_registry().project_for_profile(profile);
        let view = registry.facts();
        let mut seen = 0;
        for name in registry.command_names() {
            let spec = view.command(name).expect("a listed command resolves");
            assert!(
                std::ptr::eq(spec.spec(), registry.get(name).expect("listed")),
                "{dialect}: {name}"
            );
            seen += 1;
        }
        assert!(seen > 0, "{dialect} lists commands");
        assert!(view.command("no such command").is_none());
        assert!(view.is_over(&registry));
        assert!(view.same_facts(registry.facts()));
    }
}

#[test]
fn the_dispatch_reads_the_installed_native_tables() {
    crate::install_surfaces();
    let hooks = HookDispatch::thread();
    let llength = hooks
        .native("llength::const_fold", |table| table.const_fold)
        .expect("shipped");
    assert_eq!(llength(&["a b c"]).as_deref(), Some("3"));
    assert!(hooks.native("llength", |table| table.const_fold).is_none());
    assert!(
        hooks
            .native_ids(|table| table.const_fold)
            .contains(&"llength::const_fold")
    );
}

#[test]
fn a_hook_with_no_host_abstains() {
    let slot = pack_hooks::allocate(HookFamily::ConstFold, &HookInputs::parse(&["words"]))
        .expect("a slot");
    let call = HookCall {
        words: &[],
        version: None,
        in_event_body: false,
        option: None,
        constraints: None,
        dialect: None,
        targets: &[],
        budget: tcl_registry::value_transfer::ImplementationBudget::default(),
        depends: &[],
    };
    let hooks = HookDispatch::thread();
    assert_eq!(hooks.answer(slot, &call), HookAnswer::Abstain);
    assert!(!hooks.slot_available(slot));
}
