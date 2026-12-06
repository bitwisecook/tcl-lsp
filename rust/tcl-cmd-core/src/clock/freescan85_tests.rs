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

use tcl_dialect::{ClockFreeScan, TclVersion};

use super::super::freescan9::tests::{StrOps, UtcHost};
use super::super::{Now, dispatch};

type Expected = Result<i64, (&'static str, &'static str)>;

fn scan(version: TclVersion, input: &str, options: &[&str]) -> Expected {
    let grammar = version.release_policy().clock;
    assert_ne!(grammar.free_scan, ClockFreeScan::Tcl9);
    let now = Now {
        secs: 1_700_000_000,
        millis: 1_700_000_000_000,
        micros: 1_700_000_000_000_000,
    };
    let mut args = vec!["scan".to_owned(), input.to_owned()];
    args.extend(options.iter().map(|word| (*word).to_owned()));
    match dispatch(&mut StrOps, &args, &now, &UtcHost, grammar) {
        Ok(value) => Ok(value.parse().expect("an integer result")),
        Err(error) => {
            let message = error.message().expect("a Unicode message").to_owned();
            let code = error
                .error_code()
                .expect("a Unicode error code")
                .unwrap_or_default()
                .to_owned();
            Err((
                Box::leak(message.into_boxed_str()),
                Box::leak(code.into_boxed_str()),
            ))
        }
    }
}

/// Each row's result under 8.5 and 8.6, measured from `tclsh` 8.5.19 and
/// 8.6.18 with `TZ=UTC` and their `clock.tcl`. An empty code is Tcl's `NONE`.
#[test]
fn free_scan_matches_tclsh_8() {
    let mut failures = Vec::new();
    for &(input, options, expected_85, expected_86) in CASES {
        for (version, expected) in [
            (TclVersion::V8_5, expected_85),
            (TclVersion::V8_6, expected_86),
        ] {
            let got = scan(version, input, options);
            if got != expected {
                failures.push(format!(
                    "{version:?} {input:?} {options:?}: got {got:?}, want {expected:?}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn free_scan_refuses_locale() {
    for version in [TclVersion::V8_5, TclVersion::V8_6] {
        assert_eq!(
            scan(version, "x", &["-locale", "fr"]),
            Err((
                "legacy [clock scan] does not support -locale",
                "CLOCK flagWithLegacyFormat"
            ))
        );
    }
}

#[rustfmt::skip]
const CASES: &[(&str, &[&str], Expected, Expected)] = &[
    ("1999", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_919_999), Ok(1_699_994_340)),
    ("Jan 1 2000", &["-base", "1700000000", "-gmt", "1"], Ok(1_672_603_200), Ok(1_672_603_200)),
    ("2000-01-01 12:00", &["-base", "1700000000", "-timezone", ":Europe/Paris"], Ok(946_724_400), Ok(946_724_400)),
    ("next monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_701_043_200), Ok(1_701_043_200)),
    ("tomorrow", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_700_024_400), Ok(1_700_024_400)),
    ("1 day ago", &["-base", "1710054000", "-timezone", ":America/New_York"], Ok(1_709_960_400), Ok(1_709_960_400)),
    ("12/25/2023 3pm", &["-base", "1700000000", "-gmt", "1"], Ok(1_703_516_400), Ok(1_703_516_400)),
    ("Tue, 14 Nov 2023 22:13:20 GMT", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_700_000_000), Ok(1_700_000_000)),
    ("Tue, 14 Nov 2023 22:13:20 +0100", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"Tue, 14 Nov 2023 22:13:20 +0100\": syntax error (characters 31-31)", "")), Ok(1_699_996_400)),
    ("20231114T221320", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_000), Ok(1_700_000_000)),
    ("2023W46", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"2023W46\": more than one time of day in string", "")), Err(("unable to convert date-time string \"2023W46\": more than one time of day in string", ""))),
    ("noon", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"noon\": syntax error (characters 0-3)", "")), Err(("unable to convert date-time string \"noon\": syntax error (characters 0-3)", ""))),
    ("last month", &["-base", "1706659200", "-gmt", "1"], Ok(1_703_980_800), Ok(1_703_980_800)),
    ("+3 weeks", &["-base", "1710054000", "-timezone", ":Europe/Paris"], Ok(1_711_839_600), Ok(1_711_839_600)),
    ("yesterday 10:00 CEST", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_862_400), Ok(1_699_862_400)),
    ("garbage", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"garbage\": syntax error (characters 0-6)", "")), Err(("unable to convert date-time string \"garbage\": syntax error (characters 0-6)", ""))),
    ("", &["-base", "1700000000", "-timezone", ":Europe/Paris"], Ok(1_700_000_000), Ok(1_700_000_000)),
    ("now", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_000), Ok(1_700_000_000)),
    ("14:00 EST", &["-base", "1700000000", "-timezone", ":Europe/Paris"], Ok(1_699_988_400), Ok(1_699_988_400)),
    ("second friday of next month", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"second friday of next month\": syntax error (characters 13-15)", "")), Err(("unable to convert date-time string \"second friday of next month\": syntax error (characters 13-15)", ""))),
    ("next january", &["-base", "1700000000", "-gmt", "1"], Ok(1_705_190_400), Ok(1_705_190_400)),
    ("last march", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_677_474_000), Ok(1_677_474_000)),
    ("next 2 march", &["-base", "1710054000", "-gmt", "1"], Ok(1_773_100_800), Ok(1_773_100_800)),
    ("next february 10:00", &["-base", "1706659200", "-timezone", ":Europe/Paris"], Ok(1_709_197_200), Ok(1_709_197_200)),
    ("1 month", &["-base", "1706659200", "-gmt", "1"], Ok(1_709_164_800), Ok(1_709_164_800)),
    ("2023-01-31 1 month", &["-base", "1700000000", "-gmt", "1"], Ok(1_677_542_400), Ok(1_677_542_400)),
    ("2024-03-31 -1 month", &["-base", "1700000000", "-timezone", ":Europe/Paris"], Ok(1_709_161_200), Ok(1_709_161_200)),
    ("2024-02-29 1 year", &["-base", "1700000000", "-gmt", "1"], Ok(1_740_700_800), Ok(1_740_700_800)),
    ("2 jan 38", &["-base", "1700000000", "-gmt", "1"], Ok(2_146_003_200), Ok(2_146_003_200)),
    ("2 jan 39", &["-base", "1700000000", "-gmt", "1"], Ok(-978_220_800), Ok(-978_220_800)),
    ("1 jan 1700", &["-base", "1700000000", "-gmt", "1"], Ok(-8_519_472_000), Ok(-8_519_472_000)),
    ("15 oct 1582", &["-base", "1700000000", "-gmt", "1"], Ok(-12_218_428_800), Ok(-12_218_428_800)),
    ("Feb 31 2023", &["-base", "1700000000", "-gmt", "1"], Ok(1_677_874_980), Ok(1_677_874_980)),
    ("last friday", &["-base", "1730620000", "-timezone", ":America/New_York"], Ok(1_730_433_600), Ok(1_730_433_600)),
    ("-2 monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_228_800), Ok(1_699_228_800)),
    ("monday 1 week ago", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_833_600), Ok(1_699_833_600)),
    ("3pm next tuesday", &["-base", "1730620000", "-timezone", ":America/New_York"], Ok(1_731_441_600), Ok(1_731_441_600)),
    ("next month tuesday", &["-base", "1700000000", "-gmt", "1"], Ok(1_702_944_000), Ok(1_702_944_000)),
    ("2024-03-10 02:30", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_710_055_800), Ok(1_710_055_800)),
    ("2024-11-03 01:30", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_730_611_800), Ok(1_730_611_800)),
    ("2024-03-31 02:30", &["-base", "1700000000", "-timezone", ":Europe/Paris"], Ok(1_711_845_000), Ok(1_711_845_000)),
    ("2024-10-27 02:30", &["-base", "1700000000", "-timezone", ":Europe/Paris"], Ok(1_729_992_600), Ok(1_729_992_600)),
    ("2024-03-09 02:30 1 day", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_710_055_800), Ok(1_710_055_800)),
    ("2024-03-30 02:30 1 day", &["-base", "1700000000", "-timezone", ":Europe/Paris"], Ok(1_711_845_000), Ok(1_711_845_000)),
    ("2024-03-10 01:59:59 1 hour", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_710_057_599), Ok(1_710_057_599)),
    ("4 weeks", &["-base", "1730620000", "-timezone", ":America/New_York"], Ok(1_733_029_200), Ok(1_733_029_200)),
    ("1:00 +0530", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1:00 +0530\": syntax error (characters 10-10)", "")), Ok(1_699_903_800)),
    ("12:00 PDT", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_988_400), Ok(1_699_988_400)),
    ("+123", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"+123\": syntax error (characters 4-4)", "")), Ok(1_699_995_020)),
    ("23:59:59 +2359", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"23:59:59 +2359\": syntax error (characters 14-14)", "")), Ok(1_699_920_059)),
    ("1 jan 2020 10:00 10:00", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 10:00\": more than one time of day in string", "")), Err(("unable to convert date-time string \"1 jan 2020 10:00 10:00\": more than one time of day in string", ""))),
    ("13:00 pm", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_919_999), Ok(1_699_966_800)),
    ("Sep 15 2023 12:00:00 MEST", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"Sep 15 2023 12:00:00 MEST\": more than one time of day in string", "")), Err(("unable to convert date-time string \"Sep 15 2023 12:00:00 MEST\": more than one time of day in string", ""))),
    ("1 fortnight", &["-base", "1700000000", "-gmt", "1"], Ok(1_701_129_600), Ok(1_701_129_600)),
];
