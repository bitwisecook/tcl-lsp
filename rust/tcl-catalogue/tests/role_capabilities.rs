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

//! Dynamic role resolvers across the shipped surface set.

#[test]
fn shipped_resolvers_declare_every_emitted_role() {
    let mut count = 0;
    for surface in tcl_catalogue::SHIPPED {
        for spec in surface.specs() {
            for (name, count_resolver, resolver, layout, declared) in std::iter::once((
                spec.name,
                spec.arg_role_count_resolver,
                spec.arg_role_resolver,
                spec.arg_role_layout_resolver.is_some(),
                spec.arg_role_resolver_roles,
            ))
            .chain(spec.subcommands.iter().map(|sub| {
                (
                    sub.name,
                    sub.arg_role_count_resolver,
                    sub.arg_role_resolver,
                    sub.arg_role_layout_resolver.is_some(),
                    sub.arg_role_resolver_roles,
                )
            })) {
                if count_resolver.is_none() && resolver.is_none() && !layout {
                    continue;
                }
                count += 1;
                assert!(
                    !declared.is_empty(),
                    "{} {name} has no role capabilities",
                    spec.name
                );
                if let Some(resolve) = count_resolver {
                    for arity in 0..=6 {
                        assert!(
                            resolve(arity)
                                .iter()
                                .all(|(_, role)| declared.contains(role)),
                            "{} {name}",
                            spec.name
                        );
                    }
                }
                if let Some(resolve) = resolver {
                    for args in [
                        &[][..],
                        &["x"],
                        &["x", "x"],
                        &["x", "x", "x"],
                        &["x", "x", "x", "x"],
                    ] {
                        assert!(
                            resolve(args)
                                .iter()
                                .all(|(_, role)| declared.contains(role)),
                            "{} {name}",
                            spec.name
                        );
                    }
                }
            }
        }
    }
    assert!(
        count >= 52,
        "the shipped resolver catalogue unexpectedly shrank"
    );
}
