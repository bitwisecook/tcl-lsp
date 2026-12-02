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

//! `CRYPTO::encrypt` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
/// The command's option table, hoisted out of the spec literal so the
/// builder stays inside the line budget.
const OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-alg",
        value: OptionValue::value("ALG"),
        detail: "Encryption algorithm.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-ctx",
        value: OptionValue::value("CTX_VAR"),
        detail: "Context variable for multi-step operations.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-final",
        value: OptionValue::flag(),
        detail: "Finalize context-based operation.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-key",
        value: OptionValue::value("KEY"),
        detail: "Binary key.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-keyhex",
        value: OptionValue::value("KEY_HEX"),
        detail: "Hex-encoded key.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-iv",
        value: OptionValue::value("IV"),
        detail: "Initialization vector (binary).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-ivhex",
        value: OptionValue::value("IV_HEX"),
        detail: "Initialization vector (hex).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-padding",
        value: OptionValue::value("PADDING"),
        detail: "Padding mode (pkcs, oaep, none).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
];

pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "CRYPTO::encrypt",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "This iRules command encrypts data.",
            synopsis: &["CRYPTO::encrypt (('-padding' (pkcs | oaep | none) )"],
            snippet: "This iRules command encrypts data. A ciphertext encrypted with this\ncommand should be decryptable by third party software.\n\nCRYPTO::encrypt [-alg <>] [-ctx <> [-final]] [-key[hex] <>] [-iv[hex] <>] [<data>]\n                [-padding <\"pkcs\" | \"oaep\" | \"none\">]\n\n     * encrypts data based on several parameters\n          + alg - algorithm. ASCII string from a given list (see below)\n            The spelling is lowercase and the iRule will fail for anything\n            not in the list. In ctx mode, alg must be given in the first\n            CRYPTO:: command and cannot be modified.",
            source: "https://clouddocs.f5.com/api/irules/CRYPTO__encrypt.html",
            examples: "Encrypt an MSISDN header\n# Encrypt the MSISDN header for each request.\n# The encryption is deliberately designed to be insecure;\n# that is, the same MSISDN will always be encrypted to\n# the same ciphertext. And since the IV will always be\n# the same for each encryption, there's no need to send\n# it out with the ciphertext.\n#\nwhen SIP_REQUEST {\n    set key \"abed1ddc04fbb05856bca4a0ca60f21e\"\n    set iv \"d78d86d9084eb9239694c9a733904037\"",
            return_value: "",
        }),
        forms: &[FormSpec {
            synopsis: "CRYPTO::encrypt (('-padding' (pkcs | oaep | none) )",
            ..FormSpec::DEFAULT
        }],
        options: OPTIONS,
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            reads: true,
            connection_side: ConnectionSide::Global,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}
