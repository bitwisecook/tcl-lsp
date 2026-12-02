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
                .find(|s| s.name == "winfo")
                .unwrap()
        })
    }

    #[test]
    fn winfo_isdark_is_available_from_the_tk_91_profile_only() {
        let spec = spec();
        for (profile_name, expected) in [
            ("tcl8.4", false),
            ("tcl8.5", false),
            ("tcl8.6", false),
            ("tcl9.0", false),
            ("tcl9.1", true),
        ] {
            let profile =
                tcl_registry::model::ingress::resolve_environment(profile_name).analyser_profile();
            let floor = profile
                .library_floor_default("Tk")
                .unwrap_or_else(|| panic!("{profile_name} must pin Tk"));
            let names: Vec<_> = spec
                .subcommand_table(Some(profile.surface_query()), Some(floor), None)
                .names()
                .collect();
            assert_eq!(
                names.contains(&"isdark"),
                expected,
                "winfo isdark under {profile_name}"
            );
        }

        let isdark = spec.subcommand("isdark").expect("winfo isdark");
        assert_eq!(isdark.arity, Arity::exact(1));
        assert_eq!(isdark.return_type, Some(TclType::Boolean));
    }
}
