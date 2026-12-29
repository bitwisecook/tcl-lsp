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
//! `timerate`: how fast a script runs, given a time or a number of iterations.

use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};

use tcl_syntax::value::ValueOps;

use crate::error::CmdError;

const USAGE: &str = "?-direct? ?-calibrate? ?-overhead double? command ?time ?max-count??";
const DEFAULT_LIMIT: i64 = 1000;

/// What the engine does for `timerate`.
pub trait Timerate: ValueOps {
    /// A completion of the script that ends the command.
    type Completion;

    /// Runs the script once: `Break` where it asked to stop.
    ///
    /// # Errors
    ///
    /// A completion other than ok, `break` or `continue`.
    fn iterate(&mut self, script: &Self::Value) -> Result<ControlFlow<()>, Self::Completion>;

    /// The host's clock, in microseconds.
    fn now_micros(&self) -> i128;
}

/// Why `timerate` gave no measurement.
#[derive(Debug)]
pub enum Stopped<C> {
    /// Its words were refused.
    Refused(CmdError),
    /// The script ended it.
    Completed(C),
}

impl<C, E: Into<CmdError>> From<E> for Stopped<C> {
    fn from(error: E) -> Self {
        Self::Refused(error.into())
    }
}

/// The microseconds an iteration costs besides the script, as the last
/// `-calibrate` measured them. One value serves the process, as in Tcl.
static MEASURED_OVERHEAD: AtomicU64 = AtomicU64::new(0);

fn measured_overhead() -> f64 {
    f64::from_bits(MEASURED_OVERHEAD.load(Ordering::Relaxed))
}

fn set_measured_overhead(overhead: f64) {
    MEASURED_OVERHEAD.store(overhead.to_bits(), Ordering::Relaxed);
}

struct Request<V> {
    script: V,
    /// Milliseconds.
    limit: Option<i64>,
    most: u64,
    overhead: Option<f64>,
    calibrate: bool,
}

/// `timerate` with the words after the command.
///
/// # Errors
///
/// Refused words, or the script's own completion.
pub fn run<O: Timerate>(
    ops: &mut O,
    words: &[O::Value],
) -> Result<O::Value, Stopped<O::Completion>> {
    let request = parse(ops, words)?;
    let script = &request.script;
    if !request.calibrate {
        let limit = request.limit.unwrap_or(DEFAULT_LIMIT);
        let (count, elapsed) = measure(ops, script, limit, request.most)?;
        let overhead = request.overhead.unwrap_or_else(measured_overhead);
        return Ok(report(
            ops,
            count,
            less_overhead(elapsed, overhead, count),
            None,
        ));
    }
    match request.limit {
        None => calibrate(ops, script),
        Some(0) => {
            set_measured_overhead(0.0);
            Ok(ops.new_int(0))
        }
        Some(limit) => {
            // A negative time refines the last measurement.
            if limit > 0 {
                set_measured_overhead(f64::MAX);
            }
            calibrate_once(ops, script, limit.saturating_abs(), request.most)
        }
    }
}

fn parse<O: ValueOps>(ops: &mut O, words: &[O::Value]) -> Result<Request<O::Value>, CmdError> {
    let usage = || CmdError::wrong_args(&format!("timerate {USAGE}"));
    let (mut overhead, mut calibrate) = (None, false);
    let mut at = 0;
    while at + 1 < words.len() {
        match &*ops.as_bytes(&words[at]) {
            b"-direct" => {}
            b"-calibrate" => calibrate = true,
            b"-overhead" => {
                at += 1;
                if at + 1 >= words.len() {
                    return Err(usage());
                }
                // Tcl marks an overhead that was not given with -1.
                overhead = Some(ops.as_double(&words[at])?)
                    .filter(|given| given.to_bits() != (-1.0_f64).to_bits());
            }
            b"--" => {
                at += 1;
                break;
            }
            _ => break,
        }
        at += 1;
    }
    let (script, limit, most) = match &words[at..] {
        [script] => (script, None, None),
        [script, limit] => (script, Some(limit), None),
        [script, limit, most] => (script, Some(limit), Some(most)),
        _ => return Err(usage()),
    };
    let limit = limit.map(|limit| ops.as_int(limit)).transpose()?;
    let most = most.map(|most| ops.as_int(most)).transpose()?;
    Ok(Request {
        script: script.clone(),
        limit: limit.filter(|&limit| limit != i64::MIN),
        most: most.map_or(u64::MAX, |most| u64::try_from(most).unwrap_or(0)),
        overhead,
        calibrate,
    })
}

/// How often the script ran, and for how many microseconds.
fn measure<O: Timerate>(
    ops: &mut O,
    script: &O::Value,
    limit: i64,
    most: u64,
) -> Result<(u64, u64), Stopped<O::Completion>> {
    if most == 0 {
        return Ok((0, 0));
    }
    let start = ops.now_micros();
    let stop = start + i128::from(limit) * 1000;
    let mut count = 0;
    loop {
        let flow = ops.iterate(script).map_err(Stopped::Completed)?;
        count += 1;
        let now = ops.now_micros();
        if flow.is_break() || now >= stop || count >= most {
            return Ok((count, u64::try_from(now - start).unwrap_or(0)));
        }
    }
}

/// Measures the overhead of ever longer runs, until it settles or five seconds
/// have gone.
fn calibrate<O: Timerate>(
    ops: &mut O,
    script: &O::Value,
) -> Result<O::Value, Stopped<O::Completion>> {
    set_measured_overhead(0.0);
    measure(ops, script, 100, u64::MAX)?;
    set_measured_overhead(f64::MAX);
    let (mut limit, mut remaining) = (1000, 5000);
    loop {
        let last = measured_overhead();
        let result = calibrate_once(ops, script, limit, u64::MAX)?;
        remaining -= limit;
        limit += limit / 4;
        let overhead = measured_overhead();
        let settled = overhead < last && overhead / last > 0.9995;
        if settled || remaining <= 0 {
            return Ok(result);
        }
    }
}

fn calibrate_once<O: Timerate>(
    ops: &mut O,
    script: &O::Value,
    limit: i64,
    most: u64,
) -> Result<O::Value, Stopped<O::Completion>> {
    let (count, elapsed) = measure(ops, script, limit, most)?;
    if count > 0 {
        set_measured_overhead(measured_overhead().min(ratio(elapsed, count)));
    }
    Ok(report(ops, count, elapsed, Some(measured_overhead())))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Tcl converts both to double, and a report has six digits"
)]
fn ratio(left: u64, right: u64) -> f64 {
    left as f64 / right as f64
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Tcl converts the product to an unsigned integer"
)]
fn less_overhead(elapsed: u64, overhead: f64, count: u64) -> u64 {
    if overhead > 0.0 {
        elapsed.saturating_sub((overhead * count as f64) as u64)
    } else {
        elapsed
    }
}

/// The result list of `count` iterations in `elapsed` microseconds, headed by
/// the `overhead` that a calibration measured.
fn report<O: ValueOps>(ops: &mut O, count: u64, elapsed: u64, overhead: Option<f64>) -> O::Value {
    const PER_SECOND: u64 = 1_000_000;

    let mut items = Vec::with_capacity(8);
    if let Some(overhead) = overhead.filter(|_| count > 0) {
        items.push(ops.new_double(overhead));
        items.push(ops.new_str("µs/#-overhead"));
    }
    let (each, rate) = if let Some(each) = elapsed.checked_div(count) {
        let digits = match each {
            0..10 => 6,
            10..100 => 4,
            100..1000 => 3,
            1000..10_000 => 2,
            _ => 1,
        };
        let each = if each >= PER_SECOND {
            integer(ops, each)
        } else {
            ops.new_string(format!("{:.digits$}", ratio(elapsed, count)))
        };
        let elapsed = elapsed.max(1);
        let rate = match count.checked_mul(PER_SECOND) {
            Some(scaled) if scaled / elapsed < 100_000 => {
                let digits = match scaled / elapsed {
                    0..100 => 3,
                    100..1000 => 2,
                    _ => 1,
                };
                ops.new_string(format!("{:.digits$}", ratio(scaled, elapsed)))
            }
            Some(scaled) => integer(ops, scaled / elapsed),
            None => integer(ops, (count / elapsed).saturating_mul(PER_SECOND)),
        };
        (each, rate)
    } else {
        (ops.new_int(0), ops.new_int(0))
    };
    items.push(each);
    items.push(ops.new_str("µs/#"));
    items.push(integer(ops, count));
    items.push(ops.new_str("#"));
    items.push(rate);
    items.push(ops.new_str("#/sec"));
    if overhead.is_none() || count == 0 {
        items.push(if count == 0 {
            ops.new_int(0)
        } else {
            ops.new_string(format!("{:.3}", ratio(elapsed.max(1), 1000)))
        });
        items.push(ops.new_str("net-ms"));
    }
    ops.new_list(items)
}

fn integer<O: ValueOps>(ops: &mut O, value: u64) -> O::Value {
    ops.new_int(i64::try_from(value).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::less_overhead;

    #[test]
    fn overhead_is_taken_from_the_time_and_never_past_zero() {
        assert_eq!(less_overhead(100, 0.5, 10), 95);
        assert_eq!(less_overhead(100, 20.0, 10), 0);
        assert_eq!(less_overhead(100, -3.0, 10), 100);
    }
}
