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

#[cfg(test)]
mod tests {
    use tcl_registry::prelude::*;

    fn spec() -> &'static tcl_registry::spec::CommandSpec {
        static SPEC: std::sync::OnceLock<tcl_registry::spec::CommandSpec> =
            std::sync::OnceLock::new();
        SPEC.get_or_init(|| {
            tcl_lib_tk::tk_command_specs()
                .into_iter()
                .find(|s| s.name == "text")
                .unwrap()
        })
    }

    fn sub(name: &str) -> &'static SubCommand {
        spec()
            .subcommands
            .iter()
            .find(|sub| sub.name == name)
            .expect("subcommand exists")
    }

    fn option<'a>(sub: &'a SubCommand, name: &str) -> &'a OptionSpec {
        sub.options
            .iter()
            .find(|option| option.name == name)
            .expect("option exists")
    }

    #[test]
    fn dump_command_is_a_synchronous_three_argument_prefix() {
        let dump = sub("dump");
        let OptionValue::Takes(command) = option(dump, "-command").value else {
            panic!("dump -command takes a value")
        };
        assert_eq!(command.role, ArgRole::CommandPrefix);
        assert_eq!(command.appended_arity, AppendedArity::Exactly(3));
        assert!(dump.traits.contains(Traits::EVALUATES_CODE));
        assert!(dump.side_effects.lower_bound().iter().any(|effect| {
            effect.target == SideEffectTarget::Unknown && effect.reads && effect.writes
        }));
    }

    #[test]
    fn sync_command_is_a_deferred_zero_argument_prefix() {
        let sync = sub("sync");
        let OptionValue::Takes(command) = option(sync, "-command").value else {
            panic!("sync -command takes a value")
        };
        assert_eq!(command.role, ArgRole::CommandPrefix);
        assert_eq!(command.appended_arity, AppendedArity::Exactly(0));
        assert!(sync.arity.accepts(0));
        assert!(!sync.arity.accepts(1));
        assert!(sync.arity.accepts(2));
        assert!(sync.traits.contains(Traits::DEFERS_BODY));
        assert!(!sync.traits.contains(Traits::EVALUATES_CODE));
    }
}
