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
//! What a pack's `FIELD -native ID` names among the installed surfaces' specs.
//!
//! An id is `SCOPE::FIELD`: the command name, `command::subcommand`,
//! `command::CLASS::method`, or an owning scope followed by `::-option`; then
//! [`HookFamily::field`]. The loader checks a pack's id against it, the
//! `SpecTcl` renderer writes it, and the index here is keyed by it.

use rustc_hash::FxHashMap;

use crate::clause_shape::ClauseShapeChecker;
use crate::hover::{OptionSpec, OptionValueHook};
use crate::literal_validation::LiteralArgumentValidator;
use crate::pack_hooks::{HookFamily, TaintSinkGateFn};
use crate::registry::surfaces::Surface;
use crate::spec::{
    ArgRoleResolver, CommandPrefixResolver, CommandSpec, ConstraintsHook, ContextGate,
    ScriptTimingResolver, SubCommand,
};

/// The `-native ID` of a `family` field on `scope`.
#[must_use]
pub fn native_id(scope: &str, family: HookFamily) -> String {
    format!("{scope}::{}", family.field())
}

/// A shipped hook, one variant per family the index answers. The constant
/// folders and state-transition resolvers have tables of their own
/// ([`crate::HookTable`]).
#[derive(Debug, Clone, Copy)]
pub enum NativeHook {
    /// An `arg_role_resolver`.
    ArgRoleResolver(ArgRoleResolver),
    /// A `command_prefix_resolver`.
    CommandPrefixResolver(CommandPrefixResolver),
    /// A `script_timing_resolver`.
    ScriptTimingResolver(ScriptTimingResolver),
    /// A `taint_sink_gate`.
    TaintSinkGate(TaintSinkGateFn),
    /// A `context_gate`.
    ContextGate(ContextGate),
    /// A `literal_argument_validator`.
    LiteralArgumentValidator(LiteralArgumentValidator),
    /// A `clause_shape_check`.
    ClauseShapeCheck(ClauseShapeChecker),
    /// An option row's `-arity-hook`.
    OptionArity(OptionValueHook),
    /// A `constraints` hook.
    Constraints(ConstraintsHook),
}

impl NativeHook {
    /// The family whose field this hook fills.
    #[must_use]
    pub const fn family(self) -> HookFamily {
        match self {
            Self::ArgRoleResolver(_) => HookFamily::ArgRoleResolver,
            Self::CommandPrefixResolver(_) => HookFamily::CommandPrefixResolver,
            Self::ScriptTimingResolver(_) => HookFamily::ScriptTimingResolver,
            Self::TaintSinkGate(_) => HookFamily::TaintSinkGate,
            Self::ContextGate(_) => HookFamily::ContextGate,
            Self::LiteralArgumentValidator(_) => HookFamily::LiteralArgumentValidator,
            Self::ClauseShapeCheck(_) => HookFamily::ClauseShapeCheck,
            Self::OptionArity(_) => HookFamily::OptionArity,
            Self::Constraints(_) => HookFamily::Constraints,
        }
    }

    fn same(self, other: Self) -> bool {
        use std::ptr::fn_addr_eq;
        match (self, other) {
            (Self::ArgRoleResolver(a), Self::ArgRoleResolver(b)) => fn_addr_eq(a, b),
            (Self::CommandPrefixResolver(a), Self::CommandPrefixResolver(b)) => fn_addr_eq(a, b),
            (Self::ScriptTimingResolver(a), Self::ScriptTimingResolver(b)) => fn_addr_eq(a, b),
            (Self::TaintSinkGate(a), Self::TaintSinkGate(b)) => fn_addr_eq(a, b),
            (Self::ContextGate(a), Self::ContextGate(b)) => fn_addr_eq(a, b),
            (Self::LiteralArgumentValidator(a), Self::LiteralArgumentValidator(b)) => {
                fn_addr_eq(a, b)
            }
            (Self::ClauseShapeCheck(a), Self::ClauseShapeCheck(b)) => fn_addr_eq(a, b),
            (Self::OptionArity(a), Self::OptionArity(b)) => fn_addr_eq(a, b),
            (Self::Constraints(a), Self::Constraints(b)) => fn_addr_eq(a, b),
            _ => false,
        }
    }
}

/// What a `-native ID` names.
#[derive(Debug, Clone, Copy)]
pub enum NativeLookup {
    /// The one function every shipped spec at that id carries.
    Shipped(NativeHook),
    /// Two shipped specs carry different functions under the id, as Tcl's and
    /// iRules' `after` do, so the id cannot say which is meant.
    Ambiguous,
    /// No shipped spec carries a hook of that family there.
    Unknown,
}

/// The shipped hooks by family and id.
#[derive(Debug, Default)]
pub(crate) struct NativeIndex(FxHashMap<(HookFamily, String), NativeLookup>);

impl NativeIndex {
    /// Walk the surfaces authored in Rust. A surface registered at run time
    /// is made of packs, whose hooks no id names and whose loading may be
    /// what is asking.
    pub(crate) fn of(surfaces: &'static [&'static Surface]) -> Self {
        let mut index = Self::default();
        for surface in surfaces.iter().filter(|surface| surface.is_built()) {
            for spec in surface.specs() {
                index.command(spec);
            }
        }
        index
    }

    pub(crate) fn lookup(&self, family: HookFamily, id: &str) -> NativeLookup {
        self.0
            .get(&(family, id.to_owned()))
            .copied()
            .unwrap_or(NativeLookup::Unknown)
    }

    fn command(&mut self, spec: &CommandSpec) {
        let hooks = [
            spec.arg_role_resolver.map(NativeHook::ArgRoleResolver),
            spec.command_prefix_resolver
                .map(NativeHook::CommandPrefixResolver),
            spec.script_timing_resolver
                .map(NativeHook::ScriptTimingResolver),
            spec.taint_sink_gate.map(NativeHook::TaintSinkGate),
            spec.context_gate.map(NativeHook::ContextGate),
            spec.literal_argument_validator
                .map(NativeHook::LiteralArgumentValidator),
            spec.clause_shape_check.map(NativeHook::ClauseShapeCheck),
            spec.constraints.map(NativeHook::Constraints),
        ];
        for hook in hooks.into_iter().flatten() {
            self.record(spec.name, hook);
        }
        self.options(spec.name, spec.options);
        for sub in spec.subcommands {
            self.subcommand(&format!("{}::{}", spec.name, sub.name), sub);
        }
        if let Some(class) = spec.object_class {
            for method in class.instance_methods {
                let scope = format!("{}::{}::{}", spec.name, class.class_name, method.name);
                self.subcommand(&scope, method);
            }
        }
    }

    fn subcommand(&mut self, scope: &str, sub: &SubCommand) {
        let hooks = [
            sub.arg_role_resolver.map(NativeHook::ArgRoleResolver),
            sub.command_prefix_resolver
                .map(NativeHook::CommandPrefixResolver),
            sub.script_timing_resolver
                .map(NativeHook::ScriptTimingResolver),
            sub.literal_argument_validator
                .map(NativeHook::LiteralArgumentValidator),
            sub.constraints.map(NativeHook::Constraints),
        ];
        for hook in hooks.into_iter().flatten() {
            self.record(scope, hook);
        }
        self.options(scope, sub.options);
    }

    fn options(&mut self, scope: &str, options: &[OptionSpec]) {
        for option in options {
            if let Some(hook) = option.value_arity_hook() {
                self.record(
                    &format!("{scope}::{}", option.name),
                    NativeHook::OptionArity(hook),
                );
            }
        }
    }

    fn record(&mut self, scope: &str, hook: NativeHook) {
        let family = hook.family();
        self.0
            .entry((family, native_id(scope, family)))
            .and_modify(|held| {
                if let NativeLookup::Shipped(other) = *held
                    && !other.same(hook)
                {
                    *held = NativeLookup::Ambiguous;
                }
            })
            .or_insert(NativeLookup::Shipped(hook));
    }
}
