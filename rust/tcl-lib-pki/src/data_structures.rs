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

/// The `pki` package.

const PKI_CMDS: &[Row] = &[
    (
        "pki::encrypt",
        Arity::at_least(2),
        &["pki::encrypt input key"],
        "Encrypt a message using PKI (probably RSA).",
    ),
    (
        "pki::decrypt",
        Arity::at_least(2),
        &["pki::decrypt input key"],
        "Decrypt a message using PKI (probably RSA).",
    ),
    (
        "pki::sign",
        Arity::at_least(2),
        &["pki::sign input key"],
        "Digitally sign message input using the private key.",
    ),
    (
        "pki::verify",
        Arity::at_least(3),
        &["pki::verify signedmessage plaintext key"],
        "Verify a digital signature using a public key.",
    ),
    (
        "pki::key",
        Arity::at_least(1),
        &["pki::key key"],
        "Convert a key structure into a serialized PEM (default) or DER encoded private key suitable for other applications.",
    ),
    (
        "pki::pkcs::parse_key",
        Arity::at_least(1),
        &["pki::pkcs::parse_key key"],
        "Convert a PKCS#1 private key into a usable key, i.e.",
    ),
    (
        "pki::x509::parse_cert",
        Arity::exact(1),
        &["pki::x509::parse_cert cert"],
        "Convert an X.509 certificate to a usable (public) key.",
    ),
    (
        "pki::rsa::generate",
        Arity::at_least(1),
        &["pki::rsa::generate bitlength"],
        "Generate a new RSA key pair, the parts of which can be used as argument for ::pki::encrypt, ::pki::decrypt.",
    ),
    (
        "pki::x509::verify_cert",
        Arity::at_least(2),
        &["pki::x509::verify_cert cert trustedcerts"],
        "Verify that a trust can be found between the certificate specified in the cert argument and one of the.",
    ),
    (
        "pki::x509::validate_cert",
        Arity::at_least(1),
        &["pki::x509::validate_cert cert"],
        "Validate that a certificate is valid to be used in some capacity.",
    ),
    (
        "pki::pkcs::create_csr",
        Arity::at_least(2),
        &["pki::pkcs::create_csr keylist namelist"],
        "Generate a certificate signing request from a key pair specified in the keylist argument.",
    ),
    (
        "pki::pkcs::parse_csr",
        Arity::exact(1),
        &["pki::pkcs::parse_csr csr"],
        "Parse a Certificate Signing Request.",
    ),
    (
        "pki::x509::create_cert",
        Arity::at_least(7),
        &[
            "pki::x509::create_cert signreqlist cakeylist serial_number notBefore notAfter isCA extensions",
        ],
        "Sign a signing request (usually from ::pki::pkcs::create_csr or ::pki::pkcs::parse_csr) with a Certificate.",
    ),
];

/// Build command specs for a flat package from its table.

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

/// A row in a flat package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("pki", PKI_CMDS));
    specs
}
