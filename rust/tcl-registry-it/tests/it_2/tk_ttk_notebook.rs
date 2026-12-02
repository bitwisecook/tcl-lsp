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
                .find(|s| s.name == "ttk::notebook")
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

    #[test]
    fn notebook_cget_is_a_plain_widget_read() {
        let cget = sub("cget");
        assert!(
            (!cget.mutator
                && cget
                    .side_effects
                    .lower_bound()
                    .iter()
                    .all(|effect| !effect.writes))
        );
        assert!(
            cget.side_effects
                .lower_bound()
                .iter()
                .any(|effect| effect.reads)
        );
        assert!(
            !cget
                .side_effects
                .lower_bound()
                .iter()
                .any(|effect| effect.target == SideEffectTarget::Unknown)
        );
    }

    #[test]
    fn notebook_configure_declares_instance_option_dispatch() {
        let configure = sub("configure");
        assert!(configure.traits.is_empty());
        assert!(!configure.mutator);
        assert_eq!(configure.side_effects.lower_bound().len(), 0);
        let setter = configure
            .subcommand_forms
            .iter()
            .find(|form| form.name == "set")
            .unwrap();
        assert!(
            setter
                .traits
                .is_some_and(|traits| traits.contains(Traits::CONFIGURES_INSTANCE_OPTIONS))
        );
        assert_eq!(setter.mutator, Some(true));
        assert!(
            setter
                .side_effects
                .is_some_and(|effects| effects.lower_bound().iter().any(|effect| effect.writes))
        );
    }
}
