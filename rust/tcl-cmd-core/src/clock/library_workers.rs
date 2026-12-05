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

//! The private `::tcl::clock` workers C 8.5 and 8.6 register for the
//! script `clock.tcl`, over neutral values (`generic/tclClock.c`).

use tcl_platform::Clock;
use tcl_syntax::value::ValueOps;

use super::{C86Date, Zone, c86_iso_to_jday, c86_month_day_to_jday};
use crate::error::CmdError;

/// C's `+hhmm` (or `+hhmmss`) name for a `localtime` offset.
#[must_use]
pub fn c_offset_name(offset: i32) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let magnitude = offset.unsigned_abs();
    let mut name = format!("{sign}{:02}{:02}", magnitude / 3600, magnitude % 3600 / 60);
    if !magnitude.is_multiple_of(60) {
        name.push_str(&format!("{:02}", magnitude % 60));
    }
    name
}

/// C's `localtime` offset of the host zone at `seconds`.
#[must_use]
pub fn local_offset(clock: &dyn Clock, seconds: i64) -> i32 {
    Zone::local(clock).offset_at(seconds)
}

fn dict_get<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    key: &str,
) -> Result<Option<O::Value>, CmdError> {
    for (name, value) in ops.dict_pairs(dict)? {
        if &*ops.as_bytes(&name) == key.as_bytes() {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

/// `Tcl_DictObjPut` on a copy: an existing key keeps its place.
fn dict_put<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    key: &str,
    value: O::Value,
) -> Result<O::Value, CmdError> {
    let mut pairs = ops.dict_pairs(dict)?;
    let mut value = Some(value);
    for (name, slot) in &mut pairs {
        if &*ops.as_bytes(name) == key.as_bytes() {
            *slot = value.take().unwrap_or_else(|| slot.clone());
        }
    }
    if let Some(value) = value {
        let key = ops.new_str(key);
        pairs.push((key, value));
    }
    Ok(ops.new_dict(pairs))
}

fn fetch_field<O: ValueOps>(ops: &mut O, dict: &O::Value, key: &str) -> Result<O::Value, CmdError> {
    dict_get(ops, dict, key)?
        .ok_or_else(|| CmdError::new("expected key(s) not found in dictionary"))
}

fn fetch_int<O: ValueOps>(ops: &mut O, dict: &O::Value, key: &str) -> Result<i32, CmdError> {
    let value = fetch_field(ops, dict, key)?;
    Ok(ops.as_c_int(&value)?)
}

/// `FetchEraField`: exactly `CE` or `BCE`.
fn fetch_bce<O: ValueOps>(ops: &mut O, dict: &O::Value) -> Result<bool, CmdError> {
    let value = fetch_field(ops, dict, "era")?;
    match &*ops.as_bytes(&value) {
        b"CE" => Ok(false),
        b"BCE" => Ok(true),
        other => Err(CmdError::with_error_code(
            format!(
                "bad era \"{}\": must be CE or BCE",
                String::from_utf8_lossy(other)
            ),
            format!("TCL LOOKUP INDEX era {}", String::from_utf8_lossy(other)),
        )),
    }
}

/// `::tcl::clock::GetJulianDayFromEraYearMonthDay dict changeover`.
///
/// # Errors
/// Arity, a missing or malformed field, or a calendar extent C would wrap.
pub fn julian_day_from_era_year_month_day<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
) -> Result<O::Value, CmdError> {
    let [dict, changeover] = args else {
        return Err(CmdError::wrong_args(
            "::tcl::clock::GetJulianDayFromEraYearMonthDay dict changeover",
        ));
    };
    let mut date = C86Date {
        bce: fetch_bce(ops, dict)?,
        year: fetch_int(ops, dict, "year")?,
        month: fetch_int(ops, dict, "month")?,
        month_day: fetch_int(ops, dict, "dayOfMonth")?,
        ..C86Date::default()
    };
    let changeover = ops.as_c_int(changeover)?;
    c86_month_day_to_jday(&mut date, changeover)?;
    let julian_day = ops.new_int(i64::from(date.jday));
    dict_put(ops, dict, "julianDay", julian_day)
}

/// `::tcl::clock::GetJulianDayFromEraYearWeekDay dict changeover`.
///
/// # Errors
/// Arity, a missing or malformed field, or a calendar extent C would wrap.
pub fn julian_day_from_era_year_week_day<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
) -> Result<O::Value, CmdError> {
    let [dict, changeover] = args else {
        return Err(CmdError::wrong_args(
            "::tcl::clock::GetJulianDayFromEraYearWeekDay dict changeover",
        ));
    };
    let mut date = C86Date {
        bce: fetch_bce(ops, dict)?,
        iso_year: fetch_int(ops, dict, "iso8601Year")?,
        iso_week: fetch_int(ops, dict, "iso8601Week")?,
        weekday: fetch_int(ops, dict, "dayOfWeek")?,
        ..C86Date::default()
    };
    let changeover = ops.as_c_int(changeover)?;
    c86_iso_to_jday(&mut date, changeover)?;
    let julian_day = ops.new_int(i64::from(date.jday));
    dict_put(ops, dict, "julianDay", julian_day)
}

/// `LookupLastTransition`: the last row whose start is at or before `tick`,
/// else the first row.
fn last_transition<O: ValueOps>(
    ops: &mut O,
    rows: &[O::Value],
    tick: i64,
) -> Result<O::Value, CmdError> {
    let start = |ops: &mut O, row: &O::Value| -> Result<i64, CmdError> {
        let cell = ops
            .list_index(row, 0)?
            .ok_or_else(|| CmdError::new("time zone transition row has no start"))?;
        Ok(ops.as_int(&cell)?)
    };
    if tick < start(ops, &rows[0])? {
        return Ok(rows[0].clone());
    }
    let (mut lower, mut upper) = (0, rows.len() - 1);
    while lower < upper {
        let middle = (lower + upper).div_ceil(2);
        if tick >= start(ops, &rows[middle])? {
            lower = middle;
        } else {
            upper = middle - 1;
        }
    }
    Ok(rows[lower].clone())
}

/// `ConvertLocalToUTCUsingTable`: iterate offsets until one repeats.
fn local_to_utc_by_table<O: ValueOps>(
    ops: &mut O,
    rows: &[O::Value],
    local_seconds: i64,
) -> Result<i64, CmdError> {
    let mut seen = Vec::with_capacity(8);
    let mut seconds = local_seconds;
    loop {
        let row = last_transition(ops, rows, seconds)?;
        let offset = ops
            .list_index(&row, 1)?
            .ok_or_else(|| CmdError::new("time zone transition row has no offset"))?;
        let offset = ops.as_c_int(&offset)?;
        if seen.contains(&offset) {
            return local_seconds
                .checked_sub(i64::from(offset))
                .ok_or_else(|| CmdError::new("integer value too large to represent"));
        }
        if seen.len() == 8 {
            return Err(CmdError::new("loop in ConvertLocalToUTCUsingTable"));
        }
        seen.push(offset);
        seconds = local_seconds
            .checked_sub(i64::from(offset))
            .ok_or_else(|| CmdError::new("integer value too large to represent"))?;
    }
}

/// `::tcl::clock::ConvertLocalToUTC dict tzdata changeover`. An empty table
/// asks `localtime` (C's `mktime`) for the UTC reading of local seconds.
///
/// # Errors
/// Arity, a missing `localSeconds`, malformed numbers or table rows, or a
/// local time the host cannot represent.
pub fn convert_local_to_utc<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    clock: &dyn Clock,
) -> Result<O::Value, CmdError> {
    let [dict, tzdata, changeover] = args else {
        return Err(CmdError::wrong_args(
            "::tcl::clock::ConvertLocalToUTC dict tzdata changeover",
        ));
    };
    let local_seconds = dict_get(ops, dict, "localSeconds")?
        .ok_or_else(|| CmdError::new("key \"localseconds\" not found in dictionary"))?;
    let local_seconds = ops.as_int(&local_seconds)?;
    ops.as_c_int(changeover)?;
    let rows = ops.list_elements(tzdata)?;
    let seconds = if rows.is_empty() {
        Zone::local(clock)
            .to_utc(local_seconds)
            .map_err(|_| CmdError::new("time value too large/small to represent"))?
            .utc
    } else {
        local_to_utc_by_table(ops, &rows, local_seconds)?
    };
    let seconds = ops.new_int(seconds);
    dict_put(ops, dict, "seconds", seconds)
}

/// `::tcl::clock::getenv name`: the variable's value, or empty when unset.
///
/// # Errors
/// Arity.
pub fn getenv<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<O::Value, CmdError> {
    let [name] = args else {
        return Err(CmdError::wrong_args("::tcl::clock::getenv name"));
    };
    let name = ops.as_bytes(name);
    let value = lookup(&String::from_utf8_lossy(&name)).unwrap_or_default();
    Ok(ops.new_string(value))
}

/// `::tcl::clock::Oldscan`, the free-form `clock scan` grammar, which this
/// core does not parse.
///
/// # Errors
/// Always.
#[must_use]
pub fn oldscan() -> CmdError {
    CmdError::new("free-form clock scan is not yet supported")
}

#[cfg(test)]
mod tests {
    use super::c_offset_name;

    #[test]
    fn offset_names_follow_c_localtime() {
        assert_eq!(c_offset_name(0), "+0000");
        assert_eq!(c_offset_name(3600), "+0100");
        assert_eq!(c_offset_name(-18_000), "-0500");
        assert_eq!(c_offset_name(19_800), "+0530");
        assert_eq!(c_offset_name(-(3600 + 61)), "-010101");
    }
}
