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

//! Address classification in hover cards.

use tcl_ide_assist::hover::hover;

fn address_hover(word: &str) -> Option<String> {
    super::super::install_surfaces();
    let source = format!("set host {word}");
    let analysis = super::analyse(&source);
    hover(&source, 0, 10, &analysis, None).map(|card| card.value)
}

#[test]
fn ip_hover_classifies_private_ipv4() {
    let t = address_hover("10.0.0.1").expect("hover");
    assert!(t.contains("IPv4 address"), "{t}");
    assert!(t.contains("Private (RFC 1918)"), "{t}");
}

#[test]
fn ip_hover_classifies_loopback() {
    let t = address_hover("127.0.0.1").expect("hover");
    assert!(t.contains("Loopback"), "{t}");
}

#[test]
fn ip_hover_classifies_public_ipv4() {
    let t = address_hover("8.8.8.8").expect("hover");
    assert!(t.contains("Public"), "{t}");
}

#[test]
fn ip_hover_renders_cidr_prefix() {
    let t = address_hover("10.0.0.0/8").expect("hover");
    assert!(t.contains("CIDR network: `10.0.0.0/8`"), "{t}");
}

#[test]
fn ip_hover_classifies_ipv6_loopback() {
    let t = address_hover("::1").expect("hover");
    assert!(t.contains("IPv6 address"), "{t}");
    assert!(t.contains("Loopback"), "{t}");
}

#[test]
fn ip_hover_detects_ipv4_mapped_ipv6() {
    let t = address_hover("::ffff:192.0.2.1").expect("hover");
    assert!(t.contains("IPv4-mapped"), "{t}");
}

#[test]
fn ip_hover_rejects_non_ip_strings() {
    assert!(address_hover("hello").is_none());
    assert!(address_hover("256.256.256.256").is_none());
    assert!(address_hover("not.an.ip.address").is_none());
}
