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

//! `timerate`: option scan, measuring loop and result (C's
//! `Tcl_TimeRateObjCmd`, unchanged from 8.6 to 9.1 but for its clock).

use std::sync::atomic::{AtomicU64, Ordering};

/// The words the command takes, which C reports after the name it was called by.
pub const USAGE: &str = "?-direct? ?-calibrate? ?-overhead double? command ?time ?max-count??";

/// C's `static double measureOverhead`, in microseconds an iteration: every
/// interpreter of the process shares it.
static MEASURED_OVERHEAD: AtomicU64 = AtomicU64::new(0);

fn measured_overhead() -> f64 {
    f64::from_bits(MEASURED_OVERHEAD.load(Ordering::Relaxed))
}

fn set_measured_overhead(micros: f64) {
    MEASURED_OVERHEAD.store(micros.to_bits(), Ordering::Relaxed);
}

/// The double nearest to `count`.
fn double(count: u64) -> f64 {
    let [a, b, c, d, high @ ..] = count.to_le_bytes();
    // Both halves are exact, so only the addition rounds.
    f64::from(u32::from_le_bytes(high)) * 2f64.powi(32)
        + f64::from(u32::from_le_bytes([a, b, c, d]))
}

/// The whole part of `value`, held to the range of `u64`; 0 for a NaN.
fn whole(value: f64) -> u64 {
    if value.is_nan() || value < 1.0 {
        return 0;
    }
    if value >= 2f64.powi(64) {
        return u64::MAX;
    }
    let bits = value.to_bits();
    let significand = bits & ((1 << 52) - 1) | 1 << 52;
    match bits >> 52 {
        exponent @ ..1075 => significand >> (1075 - exponent),
        exponent => significand << (exponent - 1075),
    }
}

/// What a call asked for. Positions index the words after the command name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    calibrate: bool,
    overhead: Option<f64>,
    /// The script to measure.
    pub script: usize,
    millis: Option<i64>,
    max_count: u64,
}

/// Why the words name no measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError<E> {
    /// The wrong number of words: report [`USAGE`].
    Usage,
    /// A word the caller's own number reading refused.
    Number(E),
}

/// How one evaluation of the script ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Iteration {
    /// It completed, or left with `continue`.
    Done,
    /// It left with `break`, which ends the measurement.
    Break,
}

/// Read the words after the command name, taking each number as the runtime
/// reads it from the word at an index.
///
/// # Errors
///
/// [`ParseError`], in the order C finds the faults.
pub fn parse<E>(
    words: &[impl AsRef<[u8]>],
    mut double: impl FnMut(usize) -> Result<f64, E>,
    mut wide: impl FnMut(usize) -> Result<i64, E>,
) -> Result<Request, ParseError<E>> {
    let mut calibrate = false;
    let mut overhead = None;
    let mut script = 0;
    // An option is never the last word, and one C does not know is the script.
    while script + 1 < words.len() {
        match words[script].as_ref() {
            b"-direct" => {}
            b"-calibrate" => calibrate = true,
            b"-overhead" => {
                script += 1;
                if script + 1 >= words.len() {
                    return Err(ParseError::Usage);
                }
                overhead = Some(double(script).map_err(ParseError::Number)?);
            }
            b"--" => {
                script += 1;
                break;
            }
            _ => break,
        }
        script += 1;
    }
    if script >= words.len() || script + 3 < words.len() {
        return Err(ParseError::Usage);
    }
    let mut number = |index: usize| {
        (index < words.len())
            .then(|| wide(index).map_err(ParseError::Number))
            .transpose()
    };
    let millis = number(script + 1)?.filter(|&millis| millis != i64::MIN);
    let max_count = number(script + 2)?.map_or(u64::MAX, |count| u64::try_from(count).unwrap_or(0));
    Ok(Request {
        calibrate,
        overhead: overhead.filter(|&micros| micros.to_bits() != (-1.0_f64).to_bits()),
        script,
        millis,
        max_count,
    })
}

/// Measure `evaluate` as `request` asks, reading the time in microseconds from
/// `clock`, and answer the words of the command's result list.
///
/// # Errors
///
/// The first completion `evaluate` answers as an error, which ends the command.
pub fn run<E>(
    request: &Request,
    mut clock: impl FnMut() -> i128,
    mut evaluate: impl FnMut() -> Result<Iteration, E>,
) -> Result<Vec<String>, E> {
    let limit = request.max_count;
    if !request.calibrate {
        let sample = measure(
            request.millis.unwrap_or(1000),
            limit,
            &mut clock,
            &mut evaluate,
        )?;
        return Ok(sample.report(request.overhead.unwrap_or_else(measured_overhead)));
    }
    match request.millis {
        None => calibrate(&mut clock, &mut evaluate),
        Some(0) => {
            set_measured_overhead(0.0);
            Ok(vec!["0".to_owned()])
        }
        Some(millis) => {
            // A negative time refines the overhead already measured.
            if millis > 0 {
                set_measured_overhead(f64::MAX);
            }
            let millis = millis.saturating_abs();
            Ok(measure(millis, limit, &mut clock, &mut evaluate)?.calibrated())
        }
    }
}

/// `-calibrate` with no time: warm up, then measure for longer each time until
/// the overhead improves by 0.05% at most, or five seconds have gone.
fn calibrate<E>(
    clock: &mut impl FnMut() -> i128,
    evaluate: &mut impl FnMut() -> Result<Iteration, E>,
) -> Result<Vec<String>, E> {
    set_measured_overhead(0.0);
    measure(100, u64::MAX, clock, evaluate)?;
    set_measured_overhead(f64::MAX);
    let mut millis = 1000;
    let mut remaining = 5000;
    loop {
        let last = measured_overhead();
        let result = measure(millis, u64::MAX, clock, evaluate)?.calibrated();
        remaining -= millis;
        millis += millis / 4;
        let now = measured_overhead();
        if (now < last && now / last > 0.9995) || remaining <= 0 {
            return Ok(result);
        }
    }
}

/// A finished measurement.
#[derive(Clone, Copy, Debug)]
struct Sample {
    count: u64,
    micros: u64,
}

/// Evaluate the script until `millis` have passed or it has run `max_count`
/// times. The clock is read only as often as the time an iteration takes asks
/// for, and a next iteration that would run well past the end is not started.
fn measure<E>(
    millis: i64,
    mut max_count: u64,
    clock: &mut impl FnMut() -> i128,
    evaluate: &mut impl FnMut() -> Result<Iteration, E>,
) -> Result<Sample, E> {
    /// Iteration times are held in units of 10 ns.
    const SCALE: u64 = 100;
    const FACTORS: std::ops::RangeInclusive<u64> = 2..=50;
    /// From this factor on, the clock is read after every iteration.
    const SINGLE_ITERATION: u64 = 25;

    let start = clock();
    let stop = start + i128::from(millis) * 1000;
    let elapsed = |from: i128, to: i128| u64::try_from(to - from).unwrap_or(0);
    let (mut last, mut last_count, mut count) = (start, 0, 0_u64);
    let (mut threshold, mut factor) = (1_u64, 16_u64);
    let (mut average, mut last_average, mut estimate) = (1_u64, 1_u64, 1.0_f64);
    if max_count == 0 {
        return Ok(Sample { count, micros: 0 });
    }
    loop {
        count += 1;
        if evaluate()? == Iteration::Break {
            threshold = 1;
            max_count = 0;
        }
        threshold -= 1;
        if threshold > 0 {
            continue;
        }
        let now = clock();
        let sample = Sample {
            count,
            micros: elapsed(start, now),
        };
        if now >= stop || count >= max_count {
            return Ok(sample);
        }

        threshold = sample.micros.saturating_mul(SCALE) / count;
        if threshold > average {
            factor = if threshold > average.saturating_mul(2) {
                factor * 2
            } else {
                factor + 1
            };
        } else if factor > *FACTORS.start() {
            factor = if threshold < average / 2 {
                factor / 2
            } else {
                factor - 1
            };
        }
        factor = factor.clamp(*FACTORS.start(), *FACTORS.end());
        if threshold == 0 {
            threshold = 1;
            continue;
        }
        average = threshold;

        // Expect the next iteration to grow as the last ones did.
        let block = count - last_count;
        if last != start && block > 0 {
            let recent = elapsed(last, now).saturating_mul(SCALE) / block;
            estimate = double(recent) / double(last_average);
            last_average = recent.max(average);
        } else {
            last_average = average;
        }
        estimate *= double(last_average);
        last = now;
        last_count = count;
        let remaining = double(elapsed(now, stop).saturating_mul(SCALE)) / estimate;
        if remaining < 0.975 {
            return Ok(sample);
        }
        threshold = if count < 10 || factor >= SINGLE_ITERATION {
            1
        } else {
            (whole(remaining) / factor + 1)
                .min(100_000)
                .min(max_count - count)
        };
    }
}

impl Sample {
    /// The result of a plain call, with `overhead` taken off each iteration.
    fn report(self, overhead: f64) -> Vec<String> {
        let micros = if overhead > 0.0 {
            self.micros
                .saturating_sub(whole(overhead * double(self.count)))
        } else {
            self.micros
        };
        let mut words = Self { micros, ..self }.rate();
        // C has made the time at least one microsecond to divide by it.
        words.push(if self.count == 0 {
            "0".to_owned()
        } else {
            format!("{:.3}", double(micros.max(1)) / 1000.0)
        });
        words.push("net-ms".to_owned());
        words
    }

    /// The result of a `-calibrate` call, which keeps the lower overhead.
    fn calibrated(self) -> Vec<String> {
        if self.count == 0 {
            return self.report(0.0);
        }
        let overhead = measured_overhead().min(double(self.micros) / double(self.count));
        set_measured_overhead(overhead);
        let mut words = vec![
            tcl_syntax::number::print_double(overhead),
            "\u{b5}s/#-overhead".to_owned(),
        ];
        words.extend(self.rate());
        words
    }

    /// Microseconds an iteration, iterations, and iterations a second.
    fn rate(self) -> Vec<String> {
        let Self { count, micros } = self;
        let (each, rate) = if let Some(whole) = micros.checked_div(count) {
            let digits = match whole {
                0..10 => 6,
                10..100 => 4,
                100..1000 => 3,
                1000..10_000 => 2,
                _ => 1,
            };
            let each = if whole >= 1_000_000 {
                whole.to_string()
            } else {
                format!("{:.digits$}", double(micros) / double(count))
            };
            let micros = micros.max(1);
            let rate = if count < i64::MAX as u64 / 1_000_000 {
                let scaled = count * 1_000_000;
                match scaled / micros {
                    whole @ 100_000.. => whole.to_string(),
                    whole => {
                        let digits = match whole {
                            0..100 => 3,
                            100..1000 => 2,
                            _ => 1,
                        };
                        format!("{:.digits$}", double(scaled) / double(micros))
                    }
                }
            } else {
                (count / micros * 1_000_000).to_string()
            };
            (each, rate)
        } else {
            ("0".to_owned(), "0".to_owned())
        };
        [&each, "\u{b5}s/#", &count.to_string(), "#", &rate, "#/sec"]
            .map(str::to_owned)
            .to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_round_and_stop_at_the_range() {
        for (count, text) in [
            (0, "0"),
            (u64::from(u32::MAX) + 1, "4294967296"),
            ((1 << 53) + 1, "9007199254740992"),
            ((1 << 53) + 3, "9007199254740996"),
            (u64::MAX, "18446744073709552000"),
        ] {
            assert_eq!(double(count).to_string(), text);
        }
        for (value, count) in [
            (f64::NAN, 0),
            (-7.5, 0),
            (0.99, 0),
            (1.0, 1),
            (1234.9, 1234),
            (4_503_599_627_370_497.0, 4_503_599_627_370_497),
            (2f64.powi(63), 1 << 63),
            (2f64.powi(64), u64::MAX),
            (f64::INFINITY, u64::MAX),
        ] {
            assert_eq!(whole(value), count, "{value}");
        }
    }

    fn read(words: &[&str]) -> Result<Request, ParseError<String>> {
        let bad = |index: usize| words[index].to_owned();
        parse(
            words,
            |index| words[index].parse().map_err(|_| bad(index)),
            |index| words[index].parse().map_err(|_| bad(index)),
        )
    }

    /// Measure a script that takes `micros` an iteration on a fake clock.
    fn fake(words: &[&str], micros: i128) -> String {
        let now = std::cell::Cell::new(0);
        let step = || {
            now.set(now.get() + micros);
            Ok::<_, ()>(Iteration::Done)
        };
        run(&read(words).unwrap(), || now.get(), step)
            .unwrap()
            .join(" ")
    }

    #[test]
    fn options_are_exact_and_stop_at_the_script() {
        for (words, script) in [
            (&["x"][..], 0),
            (&["-direct"], 0),
            (&["-dir", "1"], 0),
            (&["-direct", "-overhead", "2", "x", "1", "2"], 3),
            (&["--", "-direct", "1"], 1),
            (&["-direct", "--", "x"], 2),
        ] {
            assert_eq!(read(words).unwrap().script, script, "{words:?}");
        }
        for words in [
            &[][..],
            &["-overhead", "1"],
            &["a", "1", "2", "3"],
            &["-direct", "a", "1", "2", "3"],
        ] {
            assert_eq!(read(words), Err(ParseError::Usage), "{words:?}");
        }
        for (words, bad) in [
            (&["-overhead", "z", "a", "1", "2", "3"][..], "z"),
            (&["a", "y", "z"], "y"),
            (&["a", "1", "z"], "z"),
        ] {
            assert_eq!(read(words), Err(ParseError::Number(bad.to_owned())));
        }
    }

    #[test]
    fn a_measurement_stops_at_either_limit() {
        assert_eq!(
            fake(&["-overhead", "0", "x", "1000", "3"], 20),
            "20.0000 µs/# 3 # 50000.0 #/sec 0.060 net-ms"
        );
        assert_eq!(
            fake(&["-overhead", "0", "x", "5"], 2000),
            "2000.00 µs/# 2 # 500.00 #/sec 4.000 net-ms",
            "a third iteration would end a millisecond late"
        );
        assert_eq!(
            fake(&["-overhead", "0", "x", "-5"], 2_000_000),
            "2000000 µs/# 1 # 0.500 #/sec 2000.000 net-ms"
        );
        assert_eq!(
            fake(&["-overhead", "5", "x", "100", "10"], 20),
            "15.0000 µs/# 10 # 66666.7 #/sec 0.150 net-ms"
        );
        assert_eq!(
            fake(&["-overhead", "50", "x", "100", "10"], 20),
            "0.000000 µs/# 10 # 10000000 #/sec 0.001 net-ms"
        );
        for none in ["0", "-1"] {
            assert_eq!(fake(&["x", "100", none], 20), "0 µs/# 0 # 0 #/sec 0 net-ms");
        }
    }

    #[test]
    fn a_break_counts_and_an_error_ends_the_command() {
        let mut left = 4;
        let outcome = run(
            &read(&["-overhead", "0", "x"]).unwrap(),
            || 0,
            || {
                left -= 1;
                Ok::<_, ()>(if left == 0 {
                    Iteration::Break
                } else {
                    Iteration::Done
                })
            },
        );
        assert_eq!(outcome.unwrap()[2], "4");
        let request = read(&["x"]).unwrap();
        assert_eq!(run(&request, || 0, || Err::<Iteration, _>(7)), Err(7));
    }

    /// One test, as the overhead is the process's.
    #[test]
    fn calibration_keeps_the_lowest_overhead() {
        assert_eq!(
            fake(&["-calibrate", "x", "1"], 20),
            "20.0 µs/#-overhead 20.0000 µs/# 50 # 50000.0 #/sec"
        );
        assert!(fake(&["-calibrate", "x", "-1"], 40).starts_with("20.0 "));
        assert!(fake(&["-calibrate", "x", "1"], 40).starts_with("40.0 "));
        assert_eq!(
            fake(&["x", "1", "5"], 50),
            "10.0000 µs/# 5 # 100000 #/sec 0.050 net-ms"
        );
        assert!(fake(&["-calibrate", "x"], 25).starts_with("25.0 "));
        assert_eq!(fake(&["-calibrate", "x", "0"], 1), "0");
        assert!(fake(&["x", "1", "5"], 50).starts_with("50.0000 "));
    }
}
