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

use super::*;

#[test]
fn native_decoder_options_and_strict_final_groups() {
    assert_eq!(decode_argument_layout(1, None).unwrap().data, 0);
    assert!(decode_argument_layout(2, Some(b"-strict")).unwrap().strict);
    assert_eq!(
        decode_argument_layout(2, Some(b"-str")),
        Err(DecodeArgumentsError::UnknownOption(b"-str".to_vec()))
    );
    assert_eq!(
        decode_argument_layout(3, Some(b"-strict")),
        Err(DecodeArgumentsError::WrongArity)
    );
    assert_eq!(
        hex_decode_with_strict(b"61 62", true),
        Err(DecodeError { byte: b' ', pos: 2 })
    );
    assert_eq!(base64_decode(b"YQ", true).unwrap(), b"a");
    assert_eq!(
        base64_decode(b"Y", true),
        Err(DecodeError { byte: b'Y', pos: 0 })
    );
    assert_eq!(
        base64_decode(b"YQ==\n", true),
        Err(DecodeError { byte: b'=', pos: 3 })
    );
    assert_eq!(base64_decode(b"YQ==junk", false).unwrap(), b"a");
    assert_eq!(uu_decode_with_strict(b"!", true).unwrap(), [0x82]);
    assert_eq!(
        uu_decode_with_strict(b"!8\n", true),
        Err(UuDecodeError::Short)
    );
    assert_eq!(uu_decode_with_strict(b"!8\n", false).unwrap(), b"b");
    assert_eq!(
        uu_decode_with_strict(b"z", false),
        Err(UuDecodeError::Invalid(DecodeError { byte: b'z', pos: 0 }))
    );
}

struct NumericValues;

impl super::FormatValueOps for NumericValues {
    type Value = f64;

    fn binary_format_bytes(&mut self, _: &f64) -> Result<Vec<u8>, crate::CmdError> {
        panic!("numeric binary fields must not request a string representation")
    }

    fn binary_format_integer(&mut self, _: &f64) -> Result<i64, crate::CmdError> {
        panic!("floating fields must not request an integer representation")
    }

    fn binary_format_double(&mut self, value: &f64) -> Result<f64, crate::CmdError> {
        Ok(*value)
    }

    fn binary_format_elements(&mut self, value: &f64) -> Result<Vec<f64>, crate::CmdError> {
        Ok(vec![*value])
    }
}

#[test]
fn packing_scalar_and_counted_doubles_never_formats_numeric_values() {
    let values = [1.0 / 3.0, -0.0];
    let packed = super::format_values(&mut NumericValues, b"dd*", &values).unwrap();
    let expected: Vec<_> = values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    assert_eq!(packed, expected);
}

#[test]
fn scan_retains_single_and_counted_floating_representations() {
    let values = [1.0 / 3.0, -0.0];
    let data: Vec<u8> = values
        .iter()
        .flat_map(|value: &f64| value.to_ne_bytes())
        .collect();
    assert_eq!(
        super::scan_values(&data, b"dd").unwrap(),
        vec![
            super::ScanValue::Double(values[0]),
            super::ScanValue::Double(values[1])
        ]
    );
    assert_eq!(
        super::scan_values(&data, b"d*").unwrap(),
        vec![super::ScanValue::Doubles(values.to_vec())]
    );
}

// Measured on tclsh 8.4.20 and 8.5.19: these seven are `bad field
// specifier` on 8.4 and accepted from 8.5, for both `binary format` and
// `binary scan`. Every other field letter exists on both.
/// tclsh 8.4.20 refuses `m` and the `u` suffix; 8.5.19 on accept both,
/// and `u` follows any letter before its count.
#[test]
fn release_field_set_gates_letters_and_the_unsigned_suffix() {
    use tcl_dialect::BinaryFormats;
    let pack = |fmt: &[u8], formats| {
        format_values_using(
            &mut ByteFormatOps,
            fmt,
            &[b"1".to_vec()],
            formats,
            &mut |refusal| refusal.error(),
        )
        .map_err(|error| error.message().unwrap().to_owned())
    };
    assert_eq!(
        pack(b"m", BinaryFormats::Tcl84).unwrap_err(),
        "bad field specifier \"m\""
    );
    assert_eq!(pack(b"m", BinaryFormats::Tcl85).unwrap().len(), 8);
    assert_eq!(
        pack(b"cu", BinaryFormats::Tcl84).unwrap_err(),
        "bad field specifier \"u\""
    );
    assert_eq!(pack(b"cu", BinaryFormats::Tcl85).unwrap(), [1]);
    assert_eq!(pack(b"au3", BinaryFormats::Tcl85).unwrap(), b"1\0\0");
    let mut fields = 0;
    let scanned = scan_values_using(
        &1u64.to_le_bytes(),
        b"m",
        &mut |_| {
            fields += 1;
            Ok::<(), CmdError>(())
        },
        BinaryFormats::Tcl84,
        usize::MAX,
        &mut |refusal| refusal.error(),
    );
    assert!(scanned.is_err());
    assert_eq!(fields, 0);
}

#[test]
fn specifier_min_version_matches_measured_releases() {
    for letter in b"tnmrRqQ" {
        assert_eq!(
            specifier_min_version(*letter),
            Some(tcl_dialect::TclVersion::V8_5),
            "{} should be 8.5+",
            char::from(*letter)
        );
    }
    for letter in b"aAbBhHcsSiIwWfdxX@" {
        assert_eq!(
            specifier_min_version(*letter),
            None,
            "{} exists on every release",
            char::from(*letter)
        );
    }
    // Every gated letter is a real field letter in the shared grammar.
    for letter in b"tnmrRqQ" {
        assert!(is_specifier(*letter), "{}", char::from(*letter));
    }
}

#[test]
fn shared_specifier_table_covers_q_and_q_and_release_gate() {
    let modern = specifiers(
        b"q Q su",
        signedness_available(
            tcl_dialect::DialectProfile::find("tcl8.6").expect("catalogue profile"),
        ),
    );
    assert_eq!(
        modern.iter().map(|s| s.letter).collect::<Vec<_>>(),
        vec![b'q', b'Q', b's']
    );
    assert_eq!(modern[2].modifier, Some(b'u'));

    let old = specifiers(
        b"su",
        signedness_available(
            tcl_dialect::DialectProfile::find("tcl8.4").expect("catalogue profile"),
        ),
    );
    assert_eq!(old[0].modifier, None);
}

// TIP 275 added only `u`. `s` is the short-integer field letter, so `ss`
// is two 2-byte fields on every release — verified against tclsh 8.4.20,
// 8.5.19, 8.6.18 and 9.0.4, all of which pack four bytes and scan back
// two values.
#[test]
fn short_specifier_is_a_field_not_a_modifier() {
    let fields = specifiers(b"ss", true);
    assert_eq!(
        fields.iter().map(|f| f.letter).collect::<Vec<_>>(),
        vec![b's', b's']
    );
    assert!(fields.iter().all(|f| f.modifier.is_none()));
    assert_eq!(fields[1].end, 2);
    // Two 2-byte fields — the runtime packer agrees with the grammar view.
    let packed = format(b"ss", &[b"1".as_slice(), b"2".as_slice()]).expect("ss packs");
    assert_eq!(packed.len(), 4);
}

// `GetFormatSpec` in tclBinary.c consumes a `u` after the command
// character without consulting the type, so `au` is one field on 8.5+ —
// and `binary format au 1` is a `bad field specifier "u"` error on 8.4.
#[test]
fn unsigned_suffix_follows_any_field_letter() {
    let fields = specifiers(b"au", true);
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].letter, b'a');
    assert_eq!(fields[0].modifier, Some(b'u'));
    assert_eq!(fields[0].end, 2);
    // Gated off, the `u` is ordinary text and the field ends at the letter.
    let old = specifiers(b"au", false);
    assert_eq!(old.len(), 1);
    assert_eq!(old[0].modifier, None);
    assert_eq!(old[0].end, 1);
}

#[test]
fn scan_a_field_with_huge_count_does_not_panic() {
    // An out-of-range count saturates to usize::MAX; the
    // `a`/`A` bounds check must not overflow `cur + n` (debug panic / release
    // wrap → OOB slice). `@1` advances cur to 1 first to exercise the add.
    let r = scan(b"xy", b"@1 a99999999999999999999999").expect("scan returns, no panic");
    // Not enough bytes for the huge field → the variable is unset (no
    // element scanned).
    assert!(r.is_empty(), "huge field should scan nothing: {r:?}");
    // A normal `a` field still works.
    assert_eq!(scan(b"xy", b"a2").unwrap(), vec![b"xy".to_vec()]);
}

#[test]
fn format_a_field_with_huge_count_errors_not_panics() {
    // A huge field width must be a catchable CmdError, not a
    // process-aborting "capacity overflow".
    let err = format(b"a99999999999999999999999", &[b"x"]).unwrap_err();
    assert!(err.to_string().contains("too large"), "{err}");
    // The `x` (null pad) path is guarded too.
    assert!(format(b"x99999999999999999999999", &[]).is_err());
    // A normal field still formats.
    assert_eq!(format(b"a3", &[b"hi"]).unwrap(), b"hi\0");
}

/// The size bound covers every packed output and saturates on a count
/// no allocation could hold.
#[test]
fn format_size_bound_covers_the_packed_output() {
    let cases: &[(&[u8], &[&[u8]])] = &[
        (b"H*", &[b"414243444546"]),
        (b"a3 c", &[b"foo", b"65"]),
        (b"A5", &[b"ab"]),
        (b"b*", &[b"10100000101"]),
        (b"h3", &[b"abc"]),
        (b"s*", &[b"1 2 3"]),
        (b"c2 d*", &[b"1 2 3", b"1.5 2"]),
        (b"x3 X c @10 c", &[b"1", b"2"]),
        (b"c @* c", &[b"1", b"2"]),
        (b"w", &[b"-1"]),
        (b"", &[]),
    ];
    for (fmt, args) in cases {
        let packed = format(fmt, args).expect("a valid format");
        let bound = format_size_bound(fmt, args);
        assert!(
            u64::try_from(packed.len()).unwrap() <= bound,
            "{}: {} packed past the bound {bound}",
            String::from_utf8_lossy(fmt),
            packed.len()
        );
    }
    assert_eq!(
        format_size_bound(b"x99999999999999999999999", &[]),
        u64::MAX
    );
    assert_eq!(format_size_bound(b"a2 a*", &[b"xyz", b"hello"]), 7);
}

#[test]
fn hex_round_trips() {
    assert_eq!(hex_encode(b"\x00\xff\x10"), b"00ff10");
    assert_eq!(hex_decode(b"00ff10").unwrap(), b"\x00\xff\x10");
    // whitespace is skipped
    assert_eq!(hex_decode(b"00 ff\n10").unwrap(), b"\x00\xff\x10");
    // a non-hex byte errors at its position
    assert_eq!(hex_decode(b"00g0"), Err(DecodeError { byte: b'g', pos: 2 }));
}

#[test]
fn base64_round_trips() {
    assert_eq!(base64_encode(b"Man", 0, b"\n"), b"TWFu");
    assert_eq!(base64_encode(b"Ma", 0, b"\n"), b"TWE=");
    assert_eq!(base64_encode(b"M", 0, b"\n"), b"TQ==");
    assert_eq!(base64_decode(b"TWFu", false).unwrap(), b"Man");
    assert_eq!(base64_decode(b"TWE=", false).unwrap(), b"Ma");
    assert_eq!(base64_decode(b"TQ==", false).unwrap(), b"M");
    // strict rejects a stray non-base64 byte
    assert_eq!(
        base64_decode(b"TW!u", true),
        Err(DecodeError { byte: b'!', pos: 2 })
    );
    // non-strict skips it
    assert_eq!(base64_decode(b"TW!Fu", false).unwrap(), b"Man");
}

#[test]
fn base64_wraps_at_maxlen() {
    assert_eq!(base64_encode(b"Manny", 4, b"\n"), b"TWFu\nbnk=");
}

#[test]
fn uu_round_trips() {
    let enc = uu_encode(b"Cat", 0, b"\n");
    // length byte (3 → 0x23 '#') then one 4-char group, then wrap
    assert_eq!(&enc[..1], b"#");
    assert_eq!(uu_decode(&enc), b"Cat");
}

#[test]
fn format_scan_round_trip() {
    // `a3 c`: pack "foo" + a one-byte int 65 → "fooA"; scan reverses it.
    let packed = format(b"a3 c", &[b"foo", b"65"]).unwrap();
    assert_eq!(packed, b"fooA");
    assert_eq!(
        scan(b"fooA", b"a3 c").unwrap(),
        vec![b"foo".to_vec(), b"65".to_vec()]
    );
    // hex field round-trips.
    assert_eq!(format(b"H2", &[b"4d"]).unwrap(), vec![0x4d]);
    assert_eq!(scan(&[0x4d], b"H2").unwrap(), vec![b"4d".to_vec()]);
    // big-endian 16-bit (258 = 0x0102) and a `*` list count.
    assert_eq!(format(b"S", &[b"258"]).unwrap(), vec![0x01, 0x02]);
    assert_eq!(format(b"s*", &[b"1 2 3"]).unwrap(), vec![1, 0, 2, 0, 3, 0]);
    // errors: too few arguments, and a bad field specifier.
    assert!(format(b"c", &[]).is_err());
    assert!(format(b"Z", &[]).is_err());
    // scan stops when data runs out (returns the values it managed).
    assert_eq!(scan(b"ab", b"c c c").unwrap().len(), 2);
}

#[test]
fn scan_huge_field_count_does_not_overflow() {
    // A field count from the format string is saturated to `usize::MAX`
    // by `parse_count`, so `n * size` must not overflow usize and wrap
    // *under* the bounds check (which would sneak past it, then try to
    // allocate `usize::MAX`). It must instead stop scanning, exactly
    // like the normal out-of-data path.
    // Both an integer field (`w`, size 8) and a float field (`d`, size 8):
    let huge = b"w99999999999999999999"; // count saturates to usize::MAX
    assert_eq!(scan(b"only-eight-bytes", huge).unwrap(), [] as [Vec<u8>; 0]);
    let huge_f = b"d99999999999999999999";
    assert_eq!(
        scan(b"only-eight-bytes", huge_f).unwrap(),
        [] as [Vec<u8>; 0]
    );
    // A field that *does* fit still scans (regression guard).
    assert_eq!(scan(&[0x01, 0x02], b"s1").unwrap(), vec![b"513".to_vec()]);
}
