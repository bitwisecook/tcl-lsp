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

use tcl_registry::prelude::*;

/// The `ldap` package.

const LDAP_CMDS: &[Row] = &[
    (
        "ldap::connect",
        Arity::at_least(1),
        &["ldap::connect host"],
        "Opens a LDAPv3 connection to the specified host, at the given port, and returns a token for the connection.",
    ),
    (
        "ldap::tlsoptions",
        Arity::at_least(0),
        &["ldap::tlsoptions reset"],
        "This command resets TLS options to default values.",
    ),
    (
        "ldap::secure_connect",
        Arity::at_least(1),
        &["ldap::secure_connect host"],
        "Like ::ldap::connect, except that the created connection is secured by SSL.",
    ),
    (
        "ldap::disconnect",
        Arity::exact(1),
        &["ldap::disconnect handle"],
        "Closes the ldap connection refered to by the token handle.",
    ),
    (
        "ldap::starttls",
        Arity::at_least(1),
        &["ldap::starttls handle"],
        "Start TLS negotiation on the connection denoted by handle, with TLS parameters set with ::ldap::tlsoptions.",
    ),
    (
        "ldap::bind",
        Arity::at_least(1),
        &["ldap::bind handle"],
        "This command authenticates the ldap connection refered to by the token in handle, with a user name and associated.",
    ),
    (
        "ldap::bindSASL",
        Arity::at_least(1),
        &["ldap::bindSASL handle"],
        "This command uses SASL authentication mechanisms to do a multistage bind.",
    ),
    (
        "ldap::unbind",
        Arity::exact(1),
        &["ldap::unbind handle"],
        "This command asks the ldap server to release the last bind done for the connection refered to by the token in.",
    ),
    (
        "ldap::search",
        Arity::exact(5),
        &["ldap::search handle baseObject filterString attributes options"],
        "This command performs a LDAP search below the baseObject tree using a complex LDAP search expression filterString.",
    ),
    (
        "ldap::searchInit",
        Arity::exact(5),
        &["ldap::searchInit handle baseObject filterString attributes options"],
        "This command initiates a LDAP search below the baseObject tree using a complex LDAP search expression filterString.",
    ),
    (
        "ldap::searchNext",
        Arity::exact(1),
        &["ldap::searchNext handle"],
        "This command returns the next entry from a LDAP search initiated by ::ldap::searchInit.",
    ),
    (
        "ldap::searchEnd",
        Arity::exact(1),
        &["ldap::searchEnd handle"],
        "This command terminates a LDAP search initiated by ::ldap::searchInit.",
    ),
    (
        "ldap::modify",
        Arity::at_least(3),
        &["ldap::modify handle dn attrValToReplace"],
        "This command modifies the object dn on the ldap server we are connected to via handle.",
    ),
    (
        "ldap::modifyMulti",
        Arity::at_least(3),
        &["ldap::modifyMulti handle dn attrValToReplace"],
        "This command modifies the object dn on the ldap server we are connected to via handle.",
    ),
    (
        "ldap::add",
        Arity::exact(3),
        &["ldap::add handle dn attrValueTuples"],
        "This command creates a new object using the specified dn.",
    ),
    (
        "ldap::addMulti",
        Arity::exact(3),
        &["ldap::addMulti handle dn attrValueTuples"],
        "This command is the preferred one to create a new object using the specified dn.",
    ),
    (
        "ldap::delete",
        Arity::exact(2),
        &["ldap::delete handle dn"],
        "This command removes the object specified by dn, and all its attributes from the server.",
    ),
    (
        "ldap::modifyDN",
        Arity::at_least(3),
        &["ldap::modifyDN handle dn newrdn"],
        "This command moves or copies the object specified by dn to a new location in the tree of object.",
    ),
    (
        "ldap::info",
        Arity::at_least(0),
        &["ldap::info ip handle"],
        "This command returns the IP address of the remote LDAP server the handle is connected to.",
    ),
];

/// Command-prefix callback positions for commands in the flat [`Row`] tables

/// above (which cannot carry a `command_prefixes` field), applied by name in

/// [`specs`].  Index is relative to the args after the command name.

///

/// Ground truth: the `log` man page pins the message-writer command to

/// `cmd level text` (Exactly(2)); `uevent::bind`'s handler is triggered as

/// `command tag event ?details?` — details is optional, so AtLeast(2).

const PREFIX_OVERRIDES: &[(&str, &[(u8, AppendedArity)])] = &[];

/// Build (non-pure) command specs for a package from its table.

fn rows(pkg: &'static str, table: &'static [Row]) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary)| CommandSpec {
            name,
            arity,
            hover: Some(HoverSnippet::brief(summary, synopsis, "tcllib package")),
            tcllib_package: Some(pkg),
            required_package: Some(pkg),
            ..CommandSpec::DEFAULT
        })
        .collect()
}

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("ldap", LDAP_CMDS));
    for spec in &mut specs {
        if let Some(&(_, prefixes)) = PREFIX_OVERRIDES.iter().find(|&&(n, _)| n == spec.name) {
            spec.command_prefixes = prefixes;
        }
    }
    specs
}
