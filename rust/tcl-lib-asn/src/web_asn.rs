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

/// The `asn` package (BER/DER encode + decode primitives).

const ASN_CMDS: &[Row] = &[
    (
        "asn::asnSequence",
        Arity::at_least(1),
        &["asn::asnSequence evalue..."],
        "Takes zero or more encoded values, packs them into an ASN sequence and returns its encoded binary form.",
    ),
    (
        "asn::asnSequenceFromList",
        Arity::exact(1),
        &["asn::asnSequenceFromList elist"],
        "Takes a list of encoded values, packs them into an ASN sequence and returns its encoded binary form.",
    ),
    (
        "asn::asnSet",
        Arity::at_least(1),
        &["asn::asnSet evalue..."],
        "Takes zero or more encoded values, packs them into an ASN set and returns its encoded binary form.",
    ),
    (
        "asn::asnSetFromList",
        Arity::exact(1),
        &["asn::asnSetFromList elist"],
        "Takes a list of encoded values, packs them into an ASN set and returns its encoded binary form.",
    ),
    (
        "asn::asnApplicationConstr",
        Arity::at_least(2),
        &["asn::asnApplicationConstr appNumber evalue..."],
        "Takes zero or more encoded values, packs them into an ASN application construct and returns its encoded binary.",
    ),
    (
        "asn::asnApplication",
        Arity::exact(2),
        &["asn::asnApplication appNumber data"],
        "Takes a single encoded value data, packs it into an ASN application construct and returns its encoded binary form.",
    ),
    (
        "asn::asnChoice",
        Arity::at_least(2),
        &["asn::asnChoice appNumber evalue..."],
        "Takes zero or more encoded values, packs them into an ASN choice construct and returns its encoded binary form.",
    ),
    (
        "asn::asnChoiceConstr",
        Arity::at_least(2),
        &["asn::asnChoiceConstr appNumber evalue..."],
        "Takes zero or more encoded values, packs them into an ASN choice construct and returns its encoded binary form.",
    ),
    (
        "asn::asnInteger",
        Arity::exact(1),
        &["asn::asnInteger number"],
        "Returns the encoded form of the specified integer number.",
    ),
    (
        "asn::asnEnumeration",
        Arity::exact(1),
        &["asn::asnEnumeration number"],
        "Returns the encoded form of the specified enumeration id number.",
    ),
    (
        "asn::asnBoolean",
        Arity::exact(1),
        &["asn::asnBoolean bool"],
        "Returns the encoded form of the specified boolean value bool.",
    ),
    (
        "asn::asnContext",
        Arity::exact(2),
        &["asn::asnContext context data"],
        "Takes an encoded value and packs it into a constructed value with application tag, the context number.",
    ),
    (
        "asn::asnContextConstr",
        Arity::at_least(2),
        &["asn::asnContextConstr context evalue..."],
        "Takes zero or more encoded values and packs them into a constructed value with application tag, the context number.",
    ),
    (
        "asn::asnObjectIdentifier",
        Arity::exact(1),
        &["asn::asnObjectIdentifier idlist"],
        "Takes a list of at least 2 integers describing an object identifier (OID) value, and returns the encoded value.",
    ),
    (
        "asn::asnUTCTime",
        Arity::exact(1),
        &["asn::asnUTCTime utcstring"],
        "Returns the encoded form of the specified UTC time string.",
    ),
    (
        "asn::asnNull",
        Arity::exact(0),
        &["asn::asnNull"],
        "Returns the NULL encoding.",
    ),
    (
        "asn::asnBitString",
        Arity::exact(1),
        &["asn::asnBitString string"],
        "Returns the encoded form of the specified string.",
    ),
    (
        "asn::asnOctetString",
        Arity::exact(1),
        &["asn::asnOctetString string"],
        "Returns the encoded form of the specified string.",
    ),
    (
        "asn::asnNumericString",
        Arity::exact(1),
        &["asn::asnNumericString string"],
        "Returns the string encoded as ASN.1 NumericString.",
    ),
    (
        "asn::asnPrintableString",
        Arity::exact(1),
        &["asn::asnPrintableString string"],
        "Returns the string encoding as ASN.1 PrintableString.",
    ),
    (
        "asn::asnIA5String",
        Arity::exact(1),
        &["asn::asnIA5String string"],
        "Returns the string encoded as ASN.1 IA5String.",
    ),
    (
        "asn::asnBMPString",
        Arity::exact(1),
        &["asn::asnBMPString string"],
        "Returns the string encoded as ASN.1 Basic Multilingual Plane string (Which is essentialy big-endian UCS2).",
    ),
    (
        "asn::asnUTF8String",
        Arity::exact(1),
        &["asn::asnUTF8String string"],
        "Returns the string encoded as UTF8 String.",
    ),
    (
        "asn::asnString",
        Arity::exact(1),
        &["asn::asnString string"],
        "Returns an encoded form of string, choosing the most restricted ASN.1 string type possible.",
    ),
    (
        "asn::defaultStringType",
        Arity::at_least(0),
        &["asn::defaultStringType"],
        "Selects the string type to use for the encoding of non-ASCII strings.",
    ),
    (
        "asn::asnPeekByte",
        Arity::exact(2),
        &["asn::asnPeekByte data_var byte_var"],
        "Retrieve the first byte of the data, without modifing data_var.",
    ),
    (
        "asn::asnGetLength",
        Arity::exact(2),
        &["asn::asnGetLength data_var length_var"],
        "Decode the length information for a block of BER data.",
    ),
    (
        "asn::asnGetResponse",
        Arity::exact(2),
        &["asn::asnGetResponse chan data_var"],
        "Reads an encoded ASN sequence from the channel chan and stores it into the variable named by data_var.",
    ),
    (
        "asn::asnGetInteger",
        Arity::exact(2),
        &["asn::asnGetInteger data_var int_var"],
        "Assumes that an encoded integer value is at the front of the data stored in the variable named data_var, extracts.",
    ),
    (
        "asn::asnGetEnumeration",
        Arity::exact(2),
        &["asn::asnGetEnumeration data_var enum_var"],
        "Assumes that an enumeration id is at the front of the data stored in the variable named data_var, and stores it.",
    ),
    (
        "asn::asnGetOctetString",
        Arity::exact(2),
        &["asn::asnGetOctetString data_var string_var"],
        "Assumes that a string is at the front of the data stored in the variable named data_var, and stores it into the.",
    ),
    (
        "asn::asnGetString",
        Arity::at_least(2),
        &["asn::asnGetString data_var string_var"],
        "Decodes a user-readable string.",
    ),
    (
        "asn::asnGetNumericString",
        Arity::exact(2),
        &["asn::asnGetNumericString data_var string_var"],
        "Assumes that a numeric string value is at the front of the data stored in the variable named data_var, and stores.",
    ),
    (
        "asn::asnGetPrintableString",
        Arity::exact(2),
        &["asn::asnGetPrintableString data_var string_var"],
        "Assumes that a printable string value is at the front of the data stored in the variable named data_var, and.",
    ),
    (
        "asn::asnGetIA5String",
        Arity::exact(2),
        &["asn::asnGetIA5String data_var string_var"],
        "Assumes that a IA5 (ASCII) string value is at the front of the data stored in the variable named data_var, and.",
    ),
    (
        "asn::asnGetBMPString",
        Arity::exact(2),
        &["asn::asnGetBMPString data_var string_var"],
        "Assumes that a BMP (two-byte unicode) string value is at the front of the data stored in the variable named.",
    ),
    (
        "asn::asnGetUTF8String",
        Arity::exact(2),
        &["asn::asnGetUTF8String data_var string_var"],
        "Assumes that a UTF8 string value is at the front of the data stored in the variable named data_var, and stores it.",
    ),
    (
        "asn::asnGetUTCTime",
        Arity::exact(2),
        &["asn::asnGetUTCTime data_var utc_var"],
        "Assumes that a UTC time value is at the front of the data stored in the variable named data_var, and stores it.",
    ),
    (
        "asn::asnGetBitString",
        Arity::exact(2),
        &["asn::asnGetBitString data_var bits_var"],
        "Assumes that a bit string value is at the front of the data stored in the variable named data_var, and stores it.",
    ),
    (
        "asn::asnGetObjectIdentifier",
        Arity::exact(2),
        &["asn::asnGetObjectIdentifier data_var oid_var"],
        "Assumes that a object identifier (OID) value is at the front of the data stored in the variable named data_var.",
    ),
    (
        "asn::asnGetBoolean",
        Arity::exact(2),
        &["asn::asnGetBoolean data_var bool_var"],
        "Assumes that a boolean value is at the front of the data stored in the variable named data_var, and stores it.",
    ),
    (
        "asn::asnGetNull",
        Arity::exact(1),
        &["asn::asnGetNull data_var"],
        "Assumes that a NULL value is at the front of the data stored in the variable named data_var and removes the bytes.",
    ),
    (
        "asn::asnGetSequence",
        Arity::exact(2),
        &["asn::asnGetSequence data_var sequence_var"],
        "Assumes that an ASN sequence is at the front of the data stored in the variable named data_var, and stores it.",
    ),
    (
        "asn::asnGetSet",
        Arity::exact(2),
        &["asn::asnGetSet data_var set_var"],
        "Assumes that an ASN set is at the front of the data stored in the variable named data_var, and stores it into the.",
    ),
    (
        "asn::asnGetApplication",
        Arity::at_least(2),
        &["asn::asnGetApplication data_var appNumber_var"],
        "Assumes that an ASN application construct is at the front of the data stored in the variable named data_var, and.",
    ),
    (
        "asn::asnGetContext",
        Arity::at_least(2),
        &["asn::asnGetContext data_var contextNumber_var"],
        "Assumes that an ASN context tag construct is at the front of the data stored in the variable named data_var, and.",
    ),
    (
        "asn::asnPeekTag",
        Arity::exact(4),
        &["asn::asnPeekTag data_var tag_var tagtype_var constr_var"],
        "The ::asn::asnPeekTag command can be used to take a peek at the data and decode the tag value, without removing.",
    ),
    (
        "asn::asnTag",
        Arity::at_least(1),
        &["asn::asnTag tagnumber"],
        "The ::asn::asnTag can be used to create a tag value.",
    ),
    (
        "asn::asnRetag",
        Arity::exact(2),
        &["asn::asnRetag data_var newTag"],
        "Replaces the tag in front of the data in data_var with newTag.",
    ),
];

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
    let specs = rows("asn", ASN_CMDS);
    specs
}
