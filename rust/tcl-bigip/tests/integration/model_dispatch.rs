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

//! Public strict-header and model placement contracts.

use tcl_bigip::model::ProfileType;
use tcl_bigip::model::r#gen::dispatch::parse_header_strict;
use tcl_bigip::parser::bespoke::parse_profile;
use tcl_bigip::parser::parse_bigip_conf;
use tcl_bigip::range::Range;

#[test]
fn strict_widths_preserve_historical_fallbacks() {
    let parse = parse_header_strict;
    assert_eq!(
        parse("custom profile tcp /Common/example"),
        Some((
            "custom".into(),
            "profile tcp".into(),
            "/Common/example".into()
        ))
    );
    assert_eq!(
        parse("analytics afm-sweeper scheduled-report /Common/example"),
        Some((
            "analytics".into(),
            "afm-sweeper".into(),
            "scheduled-report".into()
        ))
    );
    assert_eq!(
        parse("apm report default-report"),
        Some(("apm".into(), "report default-report".into(), String::new()))
    );
    assert_eq!(parse("sys dns"), None);
}

#[test]
fn config_keeps_typed_placements_and_the_named_singleton_boundary() {
    let configuration = parse_bigip_conf(
        r#"
auth user /Common/alice { description named }
sys dns { name-servers { 192.0.2.1 } }
security bot-defense signature "/Common/Microsoft Access" { description minimal }
ltm auth ldap /Common/remote { description rich }
sys dns /Common/identifier { name-servers { 192.0.2.2 } }
"#,
        "Common",
    );
    let placements: Vec<_> = configuration
        .objects
        .iter()
        .map(|placed| (placed.table_name, placed.full_path.as_str()))
        .collect();
    assert_eq!(
        placements,
        [
            ("auth_users", "/Common/alice"),
            ("sys_dns", ""),
            (
                "security_bot_defense_signatures",
                "/Common/Microsoft Access"
            ),
            ("ltm_auth_ldap", "/Common/remote"),
        ]
    );
}

#[test]
fn profile_parser_keeps_legacy_families_and_unknown_fallback() {
    for (subtype, expected) in [
        ("HTTP2", ProfileType::Http),
        ("http-compression", ProfileType::Http),
        ("http-proxy-connect", ProfileType::Http),
        ("web-acceleration", ProfileType::Http),
        ("AIMCP", ProfileType::Aimcp),
        ("client-ssl", ProfileType::ClientSsl),
        ("client_ssl", ProfileType::Other),
        ("persistence", ProfileType::Other),
        ("unsupported", ProfileType::Other),
    ] {
        let profile = parse_profile(
            "/Common/example",
            subtype,
            "description example",
            Range::zero(),
        );
        assert_eq!(profile.profile_type, expected, "{subtype}");
        assert_eq!(profile.description, "example");
        assert_eq!(profile.full_path, "/Common/example");
    }
}
