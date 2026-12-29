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

//! The commands C ships as ensembles and this VM implements as one builtin
//! each: their member commands (`::tcl::info::exists`), and the ensemble that
//! replaces the builtin once a script reconfigures it.

use std::rc::Rc;

use tcl_cmd_core::CmdError;
use tcl_cmd_core::ensemble::EnsembleToken;
use tcl_registry::shipped_ensembles::{
    shipped_ensemble_map, shipped_ensemble_members, shipped_ensemble_name,
};
use tcl_runtime_api::Completion;

use crate::command::{BuiltinFn, Command, EnsembleDef, NativeCommand, completion_from_cmd_error};
use crate::interp::Vm;
use crate::value::Value;

pub(crate) type Token = EnsembleToken<EnsembleDef, String>;

/// A member command: its ensemble's builtin, called with the member's word.
struct Member {
    ensemble: BuiltinFn,
    word: Value,
}

impl NativeCommand for Member {
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value> {
        let mut words = Vec::with_capacity(args.len() + 1);
        words.push(self.word.clone());
        words.extend_from_slice(args);
        (self.ensemble)(vm, &words)
    }
}

/// What a safe interpreter runs for a member it hides.
pub(crate) struct UnsafeMember(pub(crate) &'static str, pub(crate) &'static str);

impl NativeCommand for UnsafeMember {
    fn invoke(&self, _: &mut Vm, _: &[Value]) -> Completion<Value> {
        completion_from_cmd_error(CmdError::unsafe_ensemble_member(self.0, self.1))
    }
}

/// Register the member commands no command module registered itself.
pub(crate) fn register(vm: &mut Vm) {
    for name in [
        "array",
        "binary",
        "clock",
        "encoding",
        "file",
        "info",
        "namespace",
        "string",
    ] {
        let Some(Command::Builtin(ensemble)) = vm.lookup_command(name) else {
            continue;
        };
        vm.declare_namespace_key(&format!("tcl::{name}"));
        for (member, target) in shipped_ensemble_members(name) {
            if vm.lookup_command(target).is_none() {
                vm.register_native_command(
                    target.trim_start_matches("::"),
                    Rc::new(Member {
                        ensemble,
                        word: Value::string(member),
                    }),
                );
            }
        }
    }
}

/// The ensemble `written` names. A builtin C ships as an ensemble answers with
/// one of the release's own configuration.
pub(crate) fn find(vm: &Vm, written: &str) -> Option<Rc<Token>> {
    match vm.lookup_command(written)? {
        Command::Ensemble(token) => Some(token),
        Command::Builtin(_) => {
            let key = vm.resolve_command_fqn(vm.current_ns(), written)?;
            let identity = vm.builtin_identity_for_key(&key)?;
            shipped_ensemble_map(&identity, vm.runtime_version())?;
            Some(Rc::new(shipped_token(
                vm,
                shipped_ensemble_name(&identity)?,
                &key,
            )?))
        }
        _ => None,
    }
}

pub(crate) fn shipped_token(vm: &Vm, name: &'static str, key: &str) -> Option<Token> {
    let def = EnsembleDef {
        namespace: vm.namespace_token_for_written(&format!("::tcl::{name}"))?,
        map: Vec::new(),
        subcommands: None,
        prefixes: true,
        parameters: Vec::new(),
        unknown: None,
    };
    Some(EnsembleToken::new_shipped(
        def,
        format!("::{key}"),
        name,
        set_shipped_map,
    ))
}

/// Give `def` the map `release` ships for the ensemble `name`.
pub(crate) fn set_shipped_map(
    def: &mut EnsembleDef,
    name: &'static str,
    release: tcl_dialect::TclVersion,
) {
    def.map = shipped_ensemble_map(name, release)
        .unwrap_or_default()
        .iter()
        .map(|&(member, target)| {
            let words = target
                .trim_start_matches("::")
                .split(' ')
                .map(Value::string)
                .collect();
            (member.to_owned(), words)
        })
        .collect();
}
