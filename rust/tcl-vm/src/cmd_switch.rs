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

//! The `switch` builtin. Option parsing and pattern selection (exact/glob/regexp,
//! and Tcl 9.1's `-integer`, incl. `default` and the TIP #75 `-matchvar`/`-indexvar` side-channel) are the
//! shared [`tcl_cmd_core::switch`] core, over `ValueOps` + the `regex`-crate
//! engine. The VM owns the per-target parts: extracting the pattern/body pairs
//! (inline or brace-list), resolving a `-` fall-through, the variable writes, and
//! evaluating the chosen body as a transparent script (`return`/`break`/
//! `continue` propagate).
//!
//! `-regexp` switches match through the engine; exact switches still use the
//! `JUMP_TABLE` opcode, so this runtime form
//! is invoked for `-glob`/`-regexp`/`-integer`/`-nocase`/dynamic cases.

use tcl_cmd_core::switch::{self as core_switch, Selection};
use tcl_runtime_api::completion_options::ControlOptionPolicy;
use tcl_runtime_api::{Code, Completion};

use crate::cmd_regexp::CrateEngine;
use crate::command::settle_control_options;
use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("switch", cmd_switch);
    vm.register("case", cmd_case);
}

fn cmd_case(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (pattern, body) = match tcl_cmd_core::case::body(vm, args) {
        Ok(Some([pattern, body])) => (pattern, body),
        Ok(None) => return ok(Value::empty()),
        Err(error) => return vm.cmd_error(error),
    };
    let evaluation = vm.script_evaluation(std::slice::from_ref(&body));
    let completion = match vm.eval_source_as(&body.to_str(), evaluation) {
        Ok(completion) => completion,
        Err(error) => err(error.message),
    };
    if completion.code == Code::Error {
        // case retains the %.50s spelling used by Tcl 8.4's switch.
        let frame =
            core_switch::arm_frame_text(pattern.to_str().as_bytes(), tcl_dialect::TclVersion::V8_4);
        vm.append_frame_line(&String::from_utf8_lossy(&frame));
    }
    settle_control_options(completion, ControlOptionPolicy::FRESH_FORWARDED)
}

const USAGE_LIST: &str = "switch ?-option ...? string {?pattern body ...? ?default body?}";

fn cmd_switch(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    // A `switch` the release compiles runs its body with no frame of its own.
    let compiled = vm.pending.release_compiled.take().is_some();
    // Options + the `string` index are shared (the VM's argv is name-stripped).
    let version = vm.runtime_version();
    let opts = match core_switch::parse_options_for_call(vm, args, version, compiled) {
        Ok(o) => o,
        Err(e) => return vm.cmd_error(e),
    };
    let value = args[opts.value_index].clone();
    let rest = &args[opts.value_index + 1..];

    // Pattern/body pairs: a single trailing argument is the brace-list form.
    let pairs: Vec<(Value, Value)> = if rest.len() == 1 {
        let items = match rest[0].as_list() {
            Ok(i) => i,
            Err(e) => return err(e.message),
        };
        if items.is_empty() {
            return err(format!("wrong # args: should be \"{USAGE_LIST}\""));
        }
        if !items.len().is_multiple_of(2) {
            // The "misplaced comment" heuristic: a pattern beginning with `#`.
            let hint = items.iter().step_by(2).any(|p| p.to_str().starts_with('#'));
            return err(core_switch::extra_pattern_error(hint).into_message());
        }
        items
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| (c[0].clone(), c[1].clone()))
            .collect()
    } else {
        if !rest.len().is_multiple_of(2) {
            return err(core_switch::extra_pattern_error(false).into_message());
        }
        rest.as_chunks::<2>()
            .0
            .iter()
            .map(|c| (c[0].clone(), c[1].clone()))
            .collect()
    };

    // A trailing `-` fall-through body has nothing to fall through to.
    if let Some((pat, body)) = pairs.last()
        && &*body.to_str() == "-"
    {
        return err(core_switch::no_body_error(&pat.to_str()).into_message());
    }

    let patterns: Vec<Value> = pairs.iter().map(|(p, _)| p.clone()).collect();
    let sel = match core_switch::select::<Vm, CrateEngine, Value>(
        vm, &opts, &value, &patterns, version,
    ) {
        Ok(s) => s,
        Err(e) => return vm.cmd_error(e),
    };
    let Selection::Matched { index, writes } = sel else {
        return settle_control_options(ok(Value::empty()), ControlOptionPolicy::FRESH_FORWARDED);
    };
    // TIP #75 `-matchvar`/`-indexvar` writes happen before the body runs.
    for (name, val) in writes {
        if let Err(e) = vm.set_var(&name.to_str(), val) {
            return e;
        }
    }
    // Resolve a `-` fall-through to the next real body (the trailing-`-` check
    // above guarantees one exists).
    let mut b = index;
    while &*pairs[b].1.to_str() == "-" {
        b += 1;
    }
    let body = &pairs[b].1;
    let evaluation = vm.script_evaluation(std::slice::from_ref(body));
    let location = if rest.len() == 1 {
        vm.command_list_body_origin(args, 2 * b + 1, compiled)
    } else {
        vm.command_body_origin(args, opts.value_index + 2 * b + 2, compiled)
    };
    let exit = SwitchExit {
        pattern: (!compiled).then(|| pairs[index].0.clone()),
    };
    let line_base = if !compiled {
        0
    } else if rest.len() == 1 {
        vm.literal_line_base(args, args.len() - 1, Some(2 * b + 1))
    } else {
        vm.literal_line_base(args, opts.value_index + 2 * b + 2, None)
    };
    vm.enter_compiled_script(
        &body.to_str(),
        evaluation,
        location,
        line_base,
        crate::exec::CommandExit::Switch(exit),
    )
}

/// How a `switch` ends once the body it chose completes.
pub(crate) struct SwitchExit {
    /// The pattern an error names; `None` where the release compiled the
    /// `switch`, which then logs nothing of its own.
    pattern: Option<Value>,
}

impl SwitchExit {
    pub(crate) fn settle(self, vm: &mut Vm, completion: Completion<Value>) -> Completion<Value> {
        if completion.code == Code::Error {
            vm.clear_error_logged();
            match self.pattern {
                Some(pattern) => {
                    let version = vm.runtime_version();
                    let text = core_switch::arm_frame_text(pattern.to_str().as_bytes(), version);
                    vm.append_frame_line(&String::from_utf8_lossy(&text));
                }
                None if vm.error_is_body_fault() => {}
                None => vm.mark_error_logged(),
            }
        }
        settle_control_options(completion, ControlOptionPolicy::FRESH_FORWARDED)
    }
}
