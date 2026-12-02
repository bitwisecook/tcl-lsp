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

//! The Expect surface's own rows: its case list (`expect`'s pattern/action
//! clauses and flags) and its package-placed commands.

use tcl_dialect::model::{Family, PackageFloor, SpecProvider, SurfaceLayer, SurfaceQuery};
use tcl_registry::CommandRegistry;

/// Expect's case list: clause-leading flags, braced flag-shaped patterns,
/// a final pattern without an action, and its outer value options.
#[test]
fn expect_case_list_invocation_layout_is_registry_owned() {
    crate::install_surfaces();
    let expect = tcl_registry::model::static_context_for("expect").commands();
    assert!(
        expect
            .case_invocation(
                "expect",
                &["\"password:\" {send pw} -re {ye+s} {send yes} timeout {puts slow}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                ),
            )
            .is_some(),
        "clause-leading flags must not break valid Expect pattern/body pairs"
    );
    assert!(
        expect
            .case_invocation(
                "expect",
                &["{-re} {send literal}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                ),
            )
            .is_some(),
        "a braced flag-shaped pattern is literal text, not a clause flag"
    );
    assert!(
        expect
            .case_invocation(
                "expect",
                &["-re {ye+s}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                )
            )
            .is_some(),
        "Expect permits a final pattern without an action"
    );
    for args in [
        ["-timeout", "5", "ready {action}"],
        ["-i", "spawn", "ready {action}"],
    ] {
        let (_, invocation) = expect
            .case_invocation(
                "expect",
                &args,
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")]),
                ),
            )
            .expect("outer Expect value option followed by a final pattern");
        assert_eq!(invocation.clause_list_index, None, "{args:?}");
        assert_eq!(invocation.inline_clause_start, Some(2), "{args:?}");
        let clauses = tcl_registry::CaseListSpec::EXPECT
            .inline_clauses(&args, invocation.inline_clause_start.unwrap())
            .expect("one action-less inline clause");
        assert_eq!(clauses.len(), 1, "{args:?}");
        assert_eq!(clauses[0].pattern_index, 2, "{args:?}");
        assert_eq!(clauses[0].body_index, None, "{args:?}");
    }
    for pattern in ["#", ";"] {
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &[&format!(
                        "{pattern} {{send literal}} default {{send other}}"
                    )],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    ),
                )
                .is_some(),
            "{pattern:?} is a literal Tcl list pattern, not script syntax"
        );
    }
    assert!(
        expect
            .case_invocation(
                "expect",
                &["-timeout"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                )
            )
            .is_none(),
        "a value-taking clause flag without a value/pattern/body is invalid"
    );
}

#[test]
fn inline_expect_case_flags_and_actions_are_registry_owned() {
    crate::install_surfaces();
    let expect = tcl_registry::model::static_context_for("expect").commands();
    let args = [
        "-re",
        "{ye+s}",
        "{send yes}",
        "-timeout",
        "5",
        "timeout",
        "{send slow}",
    ];
    let (_, inline) = expect
        .case_invocation(
            "expect",
            &args,
            Some(
                SurfaceQuery::core(Family::Tcl, "8.6")
                    .with_packages(&[PackageFloor::named("expect")]),
            ),
        )
        .expect("inline Expect flags and value flags must parse");
    let clauses = tcl_registry::CaseListSpec::EXPECT
        .inline_clauses(&args, inline.inline_clause_start.expect("inline form"))
        .expect("inline clauses");
    assert_eq!(clauses.len(), 2);
    assert_eq!(clauses[0].pattern_index, 1);
    assert_eq!(clauses[0].body_index, Some(2));
    assert_eq!(clauses[0].mode, tcl_registry::spec::CaseMatchMode::Regexp);
    assert_eq!(clauses[1].pattern_index, 5);
    assert_eq!(clauses[1].body_index, Some(6));
    assert!(
        expect
            .case_invocation(
                "expect",
                &["-not", "ready", "{send ok}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                )
            )
            .is_some(),
        "unique Expect flag abbreviations must retain the action body"
    );
}

#[test]
#[allow(clippy::too_many_lines)] // Expect oracle layout matrix
fn expect_inline_flag_table_matches_the_oracle() {
    crate::install_surfaces();
    let expect = tcl_registry::model::static_context_for("expect").commands();
    for flag in [
        "-glob",
        "-regexp",
        "-exact",
        "-notransfer",
        "-nocase",
        "-i",
        "-indices",
        "-iread",
        "-timestamp",
        "-nobrace",
    ] {
        let args = if matches!(flag, "-i") {
            vec![flag, "spawn", "pattern", "{action}"]
        } else {
            vec![flag, "pattern", "{action}"]
        };
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &args,
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_some(),
            "canonical {flag} must parse"
        );
    }
    assert!(
        expect
            .case_invocation(
                "expect",
                &["-timeout", "5", "pattern", "{action}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                )
            )
            .is_some()
    );
    for flag in ["-gl", "-re", "-ex", "-not"] {
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &[flag, "pattern", "{action}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_some(),
            "unique abbreviation {flag} must parse"
        );
    }
    for flag in ["-g", "-r", "-e", "-noc", "-nob"] {
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &[flag, "pattern", "{action}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_some(),
            "unique canonical-prefix {flag} must remain an inline clause flag"
        );
    }
    for flag in ["-n", "-bogus"] {
        assert!(
            expect
                .case_invocation(
                    "expect",
                    &[flag, "pattern", "{action}"],
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_none(),
            "ambiguous or unknown {flag} must invalidate the invocation"
        );
    }
    let args = ["--", "-re", "{action}"];
    let (_, invocation) = expect
        .case_invocation(
            "expect",
            &args,
            Some(
                SurfaceQuery::core(Family::Tcl, "8.6")
                    .with_packages(&[PackageFloor::named("expect")]),
            ),
        )
        .expect("-- makes -re a pattern");
    let clauses = tcl_registry::CaseListSpec::EXPECT
        .inline_clauses(&args, invocation.inline_clause_start.expect("inline"))
        .expect("clause");
    assert_eq!(clauses[0].pattern_index, 1);
    assert_eq!(clauses[0].body_index, Some(2));
    let (_, omitted) = expect
        .case_invocation(
            "expect",
            &["-re", "pattern"],
            Some(
                SurfaceQuery::core(Family::Tcl, "8.6")
                    .with_packages(&[PackageFloor::named("expect")]),
            ),
        )
        .expect("omitted final action is valid");
    assert_eq!(
        tcl_registry::CaseListSpec::EXPECT
            .inline_clauses(&["-re", "pattern"], omitted.inline_clause_start.unwrap())
            .unwrap()[0]
            .body_index,
        None
    );
    assert!(
        expect
            .case_invocation(
                "expect",
                &["-nobrace", "{pattern}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                )
            )
            .is_some(),
        "-nobrace makes one braced word an action-less pattern"
    );
    let (_, brace) = expect
        .case_invocation(
            "expect",
            &["-brace", "{default {return FOLDED}}"],
            Some(
                SurfaceQuery::core(Family::Tcl, "8.6")
                    .with_packages(&[PackageFloor::named("expect")]),
            ),
        )
        .expect("exact -brace selects a clause list");
    assert_eq!(brace.clause_list_index, Some(1));
    assert!(
        expect
            .case_invocation(
                "expect",
                &["-b", "{default {return FOLDED}}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                ),
            )
            .is_none(),
        "-brace is exact-only, so -b is not a clause flag abbreviation"
    );
    assert!(
        expect
            .case_invocation(
                "expect",
                &["-brac", "{default {return FOLDED}}"],
                Some(
                    SurfaceQuery::core(Family::Tcl, "8.6")
                        .with_packages(&[PackageFloor::named("expect")])
                ),
            )
            .is_none(),
        "-brace must not accept a near-complete prefix either"
    );
    for args in [
        &["-timeout", "5", "-brace", "{default {return FOLDED}}"] as &[&str],
        &["-i", "spawn", "-brace", "{default {return FOLDED}}"],
        &["-brace", "{default {return FOLDED}}", "extra"],
    ] {
        assert!(
            expect
                .case_invocation(
                    "expect",
                    args,
                    Some(
                        SurfaceQuery::core(Family::Tcl, "8.6")
                            .with_packages(&[PackageFloor::named("expect")])
                    )
                )
                .is_none(),
            "force-list selector must be first and have one remainder: {args:?}"
        );
    }
}

#[test]
fn load_expect_dialect() {
    crate::install_surfaces();
    let mut reg = CommandRegistry::build_default();
    reg.load_surface(SurfaceLayer::Package("expect"));
    assert!(reg.get("expect").is_some() || reg.get("spawn").is_some());
}

/// The providers of a name across the compiled-in universe: Expect's
/// `system` is offered by that package alone, `dict` by a core Tcl
/// window, a name nothing defines by nobody.
#[test]
fn providers_in_any_dialect_names_who_offers_a_command() {
    crate::install_surfaces();
    let reg = CommandRegistry::build_default();
    let system = reg
        .providers_in_any_dialect("system")
        .expect("system is Expect's");
    assert!(!system.unrestricted);
    assert_eq!(system.providers, [SpecProvider::Package("expect")]);

    let dict = reg.providers_in_any_dialect("dict").expect("dict is Tcl's");
    assert!(
        dict.providers.contains(&SpecProvider::Core(Family::Tcl)),
        "{dict:?}"
    );

    assert!(
        reg.providers_in_any_dialect("no_such_command_anywhere")
            .is_none()
    );
    assert_eq!(
        reg.providers_in_any_dialect("::dict"),
        reg.providers_in_any_dialect("dict"),
        "a rooted spelling names the same providers"
    );
}
