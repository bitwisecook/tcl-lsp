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

//! Evidence-backed DNS question-name getter invocations.

use super::IruleModule;

/// What the measured context establishes about a DNS name getter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsNameGetterValidity {
    /// The invocation is a measured getter in this context.
    Valid,
    /// The invocation was measured as invalid in this context.
    Invalid,
    /// The invocation or context has not been established by the probe.
    Unknown,
    /// The invocation is not one of the measured getter forms.
    NotGetter,
}

/// Resolve only exact getter forms on the measured BIG-IP build and module.
#[must_use]
pub fn dns_name_getter(
    command: &str,
    args: &[&str],
    version: Option<&str>,
    module: Option<IruleModule>,
    event: Option<&str>,
) -> DnsNameGetterValidity {
    use DnsNameGetterValidity::{Invalid, NotGetter, Unknown, Valid};
    let command = tcl_syntax::naming::unroot_rooted_key(command).unwrap_or(command);
    let getter = match (command, args) {
        ("DNS::question", ["name"]) => 0,
        ("DNS::rrname", []) => 1,
        _ => return NotGetter,
    };
    if version != Some("21.1.0.1") || module != Some(IruleModule::Gtm) {
        return Unknown;
    }
    match (getter, event) {
        (0, Some("DNS_REQUEST")) | (1, Some("DNS_REQUEST" | "LB_SELECTED")) => Valid,
        (0, Some("LB_SELECTED")) => Invalid,
        _ => Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_cells_do_not_extend_to_unknown_contexts() {
        use DnsNameGetterValidity::{Invalid, NotGetter, Unknown, Valid};
        let query = |command, args: &[&str], version, module, event| {
            dns_name_getter(command, args, version, module, event)
        };
        let gtm = Some(IruleModule::Gtm);
        let build = Some("21.1.0.1");
        assert_eq!(
            query("DNS::question", &["name"], build, gtm, Some("DNS_REQUEST")),
            Valid
        );
        assert_eq!(
            query("DNS::question", &["name"], build, gtm, Some("LB_SELECTED")),
            Invalid
        );
        for event in ["DNS_REQUEST", "LB_SELECTED"] {
            assert_eq!(query("::DNS::rrname", &[], build, gtm, Some(event)), Valid);
        }
        assert_eq!(
            query("DNS::rrname", &[], build, gtm, Some("HTTP_REQUEST")),
            Unknown
        );
        assert_eq!(
            query("DNS::rrname", &[], None, gtm, Some("DNS_REQUEST")),
            Unknown
        );
        assert_eq!(
            query("DNS::rrname", &[], build, None, Some("DNS_REQUEST")),
            Unknown
        );
        assert_eq!(
            query("wideip", &["name"], build, gtm, Some("DNS_REQUEST")),
            NotGetter
        );
    }
}
