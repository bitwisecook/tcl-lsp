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

//! `ip_addr` iRules command.
//!
//! A current command, not an alias of `IP::addr`: BIG-IP 21.1.0.1's TMM
//! command table registers it with its own handler, and its grammar is
//! `ip_addr TYPE IP_ADDR` (the second word checked by
//! `BIGIP::jet_checkIpAddress`). The man page's example `[ip_addr tmm_if]`
//! has one argument, which the grammar does not admit; the row follows the
//! grammar until the optional form is confirmed. The values of `TYPE`
//! (`tmm_if` among them) are not listed in either source. The documentation
//! says `ANY_EVENT`, but the 21.1 checker refuses it in `RULE_INIT`.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "ip_addr",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::new(2, 2),
        hover: Some(HoverSnippet {
            summary: "Get some specific IP address.",
            synopsis: &["ip_addr TYPE IP_ADDR"],
            snippet: "Returns the IP address of a tmm, tmm interface, localhost, etc.\n\nIntroduced in BIG-IP 12.1.0. Not an alias of `IP::addr`, which compares and masks addresses.",
            source: "https://clouddocs.f5.com/api/irules/ip_addr.html",
            examples: "",
            return_value: "The requested IP address.",
        }),
        excluded_events: &["RULE_INIT"],
        forms: &[FormSpec {
            synopsis: "ip_addr TYPE IP_ADDR",
            ..FormSpec::DEFAULT
        }],
        required_package: Some("f5-irules-cmds"),
        lifecycle: Lifecycle::introduced_in("12.1.0"),
        ..CommandSpec::DEFAULT
    }
}
