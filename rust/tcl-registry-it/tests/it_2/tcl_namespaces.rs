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

use tcl_dialect::model::{Family, SurfaceQuery};

use tcl_registry::private_tcl_namespaces::*;

fn classify(cmd: &str) -> Option<PrivateTclNamespaceCall> {
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    classify_private_tcl_namespace_call(cmd, registry, Some(SurfaceQuery::core(Family::Tcl, "9.0")))
}

#[test]
fn required_package_namespace_advice_preserves_literal_package_colons() {
    super::install_surfaces();
    for command in [
        "tcl::dict",
        "::tcl::dict::member",
        "::::tcl:::dict:::member",
    ] {
        assert!(required_package_namespace_advice_covers(
            "tcl::dict",
            command
        ));
    }
    for package in [
        "",
        ":tcl::dict",
        "::tcl::dict",
        "::::tcl::dict",
        "Tcl::dict",
        "tcl::dictionary",
    ] {
        assert!(!required_package_namespace_advice_covers(
            package,
            "::tcl::dict::member"
        ));
    }
    assert!(required_package_namespace_advice_covers(
        ":provider",
        ":provider::member"
    ));
    assert!(!required_package_namespace_advice_covers(
        "provider",
        ":provider::member"
    ));
}

#[test]
fn qualified_and_bare_spellings_both_classify() {
    super::install_surfaces();
    for cmd in ["::tcl::dict::create", "tcl::dict::create"] {
        let call = classify(cmd).unwrap();
        assert_eq!(call.public_command, "dict");
        assert_eq!(call.suggestion.as_deref(), Some("dict create"));
    }
}

#[test]
fn whole_namespace_flags_a_non_subcommand_tail_without_a_suggestion() {
    super::install_surfaces();
    // `GetSystemTimeZone` is real private `::tcl::clock` machinery but
    // no `clock` subcommand, so there is nothing safe to suggest.
    let call = classify("::tcl::clock::GetSystemTimeZone").unwrap();
    assert_eq!(call.public_command, "clock");
    assert_eq!(call.suggestion, None);
    // A multi-level tail likewise never yields a `dict a::b` suggestion.
    assert_eq!(classify("::tcl::dict::a::b").unwrap().suggestion, None);
    // Nor does a subcommand name the user invented.
    assert_eq!(classify("::tcl::dict::mycustom").unwrap().suggestion, None);
}

#[test]
fn every_whole_namespace_classifies() {
    super::install_surfaces();
    for ns in private_tcl_namespaces()
        .iter()
        .filter(|n| n.tail_rule == TailRule::Whole)
    {
        let cmd = format!("::tcl::{}::sub", ns.namespace);
        let call = classify(&cmd).unwrap_or_else(|| panic!("expected {cmd} to classify"));
        assert_eq!(call.public_command, ns.namespace);
    }
}

#[test]
fn public_tcllib_channel_packages_are_never_private() {
    super::install_surfaces();
    // The whole `tcl::chan::*` public surface (tcllib
    // `modules/virtchannel_base`) must stay clear of W143.
    for cmd in [
        "tcl::chan::memchan",
        "::tcl::chan::memchan",
        "tcl::chan::fifo",
        "tcl::chan::cat",
        "tcl::chan::null",
        "tcl::chan::random",
        "tcl::chan::string",
        "tcl::chan::variable",
        "tcl::chan::zero",
    ] {
        assert_eq!(classify(cmd), None, "{cmd} is a public tcllib package");
    }
    // An unregistered name under the shared namespace is not assumed
    // private either — only a genuine `chan` subcommand is.
    assert_eq!(classify("tcl::chan::somebodyelses"), None);
}

#[test]
fn genuine_chan_ensemble_backing_still_classifies() {
    super::install_surfaces();
    let call = classify("::tcl::chan::truncate").unwrap();
    assert_eq!(call.public_command, "chan");
    assert_eq!(call.suggestion.as_deref(), Some("chan truncate"));
}

#[test]
fn written_separator_runs_use_the_selected_source_namespace_geometry() {
    super::install_surfaces();
    for head in [":::tcl:::dict:::create", "::::tcl::::dict::::create"] {
        let call = classify(head).unwrap();
        assert_eq!(call.suggestion.as_deref(), Some("dict create"));
    }
    assert_eq!(classify(":::tcl:::dictionary:::create"), None);
    assert_eq!(classify(":::tcl:::dict::"), None);
    assert_eq!(classify(":::tcl:::chan:::memchan"), None);
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    assert_eq!(
        classify_private_tcl_namespace_call(
            "::tcl::dict::create",
            registry,
            Some(SurfaceQuery::core(Family::Jim, "0.84")),
        ),
        None,
    );
}

#[test]
fn near_miss_namespace_not_flagged() {
    super::install_surfaces();
    assert_eq!(classify("::tcl::dictionary::foo"), None);
}

#[test]
fn users_own_tcl_scoped_namespace_not_flagged() {
    super::install_surfaces();
    assert_eq!(classify("::tcl::mycustom::foo"), None);
}

#[test]
fn public_documented_tcl_namespaces_not_flagged() {
    super::install_surfaces();
    for cmd in ["::tcl::mathop::+", "tcl::mathop::+"] {
        assert_eq!(classify(cmd), None);
    }
    for cmd in ["::tcl::mathfunc::sin", "tcl::mathfunc::sin"] {
        assert_eq!(classify(cmd), None);
    }
    // `tcl::prefix` is a real, public, documented command (Tcl 8.6+),
    // invoked as `tcl::prefix match ...` — a single command word with an
    // ordinary subcommand argument, not a `::`-qualified private
    // namespace member, so it has no `::` tail to classify at all.
    for cmd in ["tcl::prefix", "::tcl::prefix"] {
        assert_eq!(classify(cmd), None);
    }
}

#[test]
fn ordinary_public_command_not_flagged() {
    super::install_surfaces();
    assert_eq!(classify("dict"), None);
    assert_eq!(classify("dict create"), None);
}

#[test]
fn bare_namespace_with_no_tail_not_flagged() {
    super::install_surfaces();
    assert_eq!(classify("::tcl::dict"), None);
    assert_eq!(classify("::tcl::dict::"), None);
}
