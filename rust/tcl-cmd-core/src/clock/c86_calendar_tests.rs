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
fn retained_c86_numeric_calendar_rows() {
    let protocol =
        tcl_syntax::native_string::NativeStringProtocol::C(tcl_dialect::TclVersion::V8_6);
    let literals = DateFieldLiterals {
        keys: C86_DATE_FIELD_KEYS.map(Vec::from),
        ce: b"CE".to_vec(),
        bce: b"BCE".to_vec(),
    };
    let mut compared = 0;
    for row in include_str!("../../../../experiments/name-handling/results/runtime-c86-real-suites/get-date-fields-question/capture-01/8.6.18/values/stdout.txt").lines() {
        if !row.starts_with("ROW ") { continue; }
        let words = tcl_syntax::list::split_native_list_bytes(row.as_bytes(), protocol).unwrap();
        if words[3].as_ref() != b"0" || words[1].as_ref() == b"empty-tzdata" { continue; }
        let expected = tcl_syntax::list::split_native_list_bytes(&words[5], protocol).unwrap().into_iter().map(std::borrow::Cow::into_owned).collect::<Vec<_>>();
        let value = |key: &[u8]| expected.as_chunks::<2>().0.iter().find(|pair| pair[0] == key).unwrap()[1].clone();
        let integer = |key: &[u8]| std::str::from_utf8(&value(key)).unwrap().parse::<i64>().unwrap();
        let changeover = match words[1].as_ref() {
            b"julian-calendar" => i32::MAX,
            b"gregorian-forced" => 0,
            b"changeover-before" | b"changeover-at" => 2_299_161,
            b"changeover-unsigned" => -1,
            _ => 2_361_222,
        };
        let fields = c86_calendar_fields(integer(b"seconds"), i32::try_from(integer(b"tzOffset")).unwrap(), changeover).unwrap();
        let actual = C86_DATE_FIELD_KEYS.into_iter().zip(c86_date_values(&fields,&value(b"tzName"),&literals))
            .flat_map(|(key, role)| {
                let bytes = match role {
                    C86DateValue::Wide(number) => number.to_string().into_bytes(),
                    C86DateValue::Int(number) => number.to_string().into_bytes(),
                    C86DateValue::Original(bytes) => bytes,
                };
                [key.to_vec(), bytes]
            }).collect::<Vec<_>>();
        assert_eq!(actual, expected, "{row}");
        compared += 1;
    }
    assert_eq!(compared, 16);
}

/// tclsh 8.5.19 and 8.6.18 wrap the sums and the `(int)` Julian day.
#[test]
fn native_calendar_extremes_wrap_like_c() {
    let wide = super::calendar_fields(i64::MAX, 0, 2_361_222, false).unwrap();
    assert_eq!(
        (wide.julian_day, wide.year, wide.month, wide.day_of_month),
        (581_465_808, 1_587_287, 3, 17)
    );
    let truncated = super::calendar_fields(i64::MAX, 0, 2_361_222, true).unwrap();
    assert_eq!(
        (
            truncated.julian_day,
            truncated.bce,
            truncated.year,
            truncated.day_of_month
        ),
        (-576_584_632, true, 1_583_316, 24)
    );
    let low = super::calendar_fields(i64::MIN, 0, 2_361_222, false).unwrap();
    assert_eq!(
        (low.julian_day, low.day_of_month, low.day_of_week),
        (-576_584_633, 23, 6)
    );
}
