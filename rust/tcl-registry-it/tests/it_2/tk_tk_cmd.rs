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
                .find(|s| s.name == "tk")
                .unwrap()
        })
    }

    fn subcommands_for_profile(name: &str) -> Vec<&'static str> {
        let profile = tcl_registry::model::ingress::resolve_environment(name).analyser_profile();
        let floor = profile
            .library_floor_default("Tk")
            .unwrap_or_else(|| panic!("{name} must pin Tk"));
        spec()
            .subcommand_table(Some(profile.surface_query()), Some(floor), None)
            .names()
            .collect()
    }

    #[test]
    fn tk_subcommands_follow_the_official_release_profiles() {
        // doc/tk.n at the corresponding upstream release tags:
        // core-8-4-20, core-8-5-19, core-8-6-16, core-9-0-4,
        // and core-9-1-b0.
        let common = [
            "appname",
            "caret",
            "scaling",
            "useinputmethods",
            "windowingsystem",
        ];
        let expected = [
            ("tcl8.4", common.to_vec()),
            ("tcl8.5", [common.as_slice(), &["inactive"]].concat()),
            (
                "tcl8.6",
                [common.as_slice(), &["busy", "fontchooser", "inactive"]].concat(),
            ),
            (
                "tcl9.0",
                [
                    common.as_slice(),
                    &[
                        "busy",
                        "fontchooser",
                        "inactive",
                        "print",
                        "sysnotify",
                        "systray",
                    ],
                ]
                .concat(),
            ),
            (
                "tcl9.1",
                [
                    common.as_slice(),
                    &[
                        "accessible",
                        "attribtable",
                        "busy",
                        "fileicon",
                        "fontchooser",
                        "inactive",
                        "print",
                        "sysnotify",
                        "systray",
                    ],
                ]
                .concat(),
            ),
        ];

        for (profile, mut want) in expected {
            let mut got = subcommands_for_profile(profile);
            got.sort_unstable();
            want.sort_unstable();
            assert_eq!(got, want, "tk subcommands under {profile}");
        }
    }

    #[test]
    fn newer_tk_forms_keep_their_documented_outer_arities() {
        let spec = spec();
        for (name, arity) in [
            ("attribtable", Arity::exact(1)),
            ("fileicon", Arity::exact(2)),
            ("print", Arity::exact(1)),
            ("sysnotify", Arity::exact(2)),
        ] {
            assert_eq!(spec.subcommand(name).expect(name).arity, arity, "tk {name}");
        }
        for name in ["accessible", "systray"] {
            assert_eq!(
                spec.subcommand(name).expect(name).arity,
                Arity::at_least(1),
                "tk {name} remains an accurately bounded opaque ensemble"
            );
        }
    }
}
