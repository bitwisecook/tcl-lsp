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

//! `::tcl::unsupported::clock::configure`, C's `ClockConfigureObjCmd`: the
//! settings that an interpreter keeps for `clock` since Tcl 9.0.

use tcl_dialect::TclVersion;
use tcl_syntax::value::{ValueError, ValueOps};

use crate::error::CmdError;
use crate::prefix::{OptionTable, Resolution};

/// What bounds a scan, and how it completes a year of two digits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// The century of the years below [`Self::century_switch`].
    pub(super) century: i32,
    /// The first year of two digits that is in the century before.
    pub(super) century_switch: i32,
    pub(super) min_year: i32,
    pub(super) max_year: i32,
    /// The last Julian Day, with its fraction, that a scan may name.
    pub(super) max_julian_day: f64,
    /// What `clock scan` does without `-validate`.
    pub(super) validate: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            century: 2000,
            century_switch: 38,
            min_year: i32::MIN,
            max_year: i32::MAX,
            max_julian_day: 5_373_484.499_999_994,
            validate: true,
        }
    }
}

/// The settings of one interpreter.
///
/// The locales and zones are those that `clock.tcl` stores for C's caches. We
/// have no such caches, so they are only kept and given back.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    limits: Limits,
    default_locale: String,
    current_locale: String,
    setup_zone: String,
    system_zone: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            limits: Limits::default(),
            default_locale: "C".to_owned(),
            current_locale: String::new(),
            setup_zone: String::new(),
            system_zone: String::new(),
        }
    }
}

const OPTIONS_9_0: OptionTable = OptionTable::abbreviating(
    "option",
    &[
        "-default-locale",
        "-clear",
        "-current-locale",
        "-year-century",
        "-century-switch",
        "-min-year",
        "-max-year",
        "-max-jdn",
        "-validate",
        "-init-complete",
        "-setup-tz",
        "-system-tz",
    ],
);
const OPTIONS_9_1: OptionTable = OptionTable::abbreviating(
    "option",
    &[
        "-default-locale",
        "-clear",
        "-current-locale",
        "-year-century",
        "-century-switch",
        "-min-year",
        "-max-year",
        "-max-jdn",
        "-validate",
        "-setup-tz",
        "-system-tz",
    ],
);

impl Settings {
    /// What [`super::dispatch`] needs of them.
    #[must_use]
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// `configure ?-option ?value? ...?`. The result is the value of the last
    /// option.
    ///
    /// # Errors
    /// An unknown option or a value of the wrong type. The options before it
    /// are set by then.
    pub fn configure<O, V>(
        &mut self,
        ops: &mut O,
        args: &[V],
        release: TclVersion,
    ) -> Result<V, CmdError>
    where
        O: ValueOps<Value = V>,
        V: Clone,
    {
        let options = if release < TclVersion::V9_1 {
            OPTIONS_9_0
        } else {
            OPTIONS_9_1
        };
        let mut result = ops.new_str("");
        for pair in args.chunks(2) {
            let (word, value) = (&pair[0], pair.get(1));
            let word = ops.as_str(word).to_string();
            let (Resolution::Exact(index) | Resolution::UniquePrefix(index)) =
                options.resolve(word.as_bytes())
            else {
                let error = options
                    .index_of_str(&word)
                    .expect_err("the word matches no option");
                return Err(CmdError::with_error_code(
                    error.message(),
                    tcl_syntax::list::join_list(["CLOCK", "badOption", &word]),
                ));
            };
            let name = options.names()[index];
            if let Some(value) = value {
                self.set(ops, name, value)?;
                result = match name {
                    "-clear" | "-init-complete" => continue,
                    "-validate" => ops.new_bool(self.limits.validate),
                    _ => value.clone(),
                };
            } else {
                result = self.read(ops, name);
            }
        }
        Ok(result)
    }

    fn set<O, V>(&mut self, ops: &mut O, name: &str, value: &V) -> Result<(), CmdError>
    where
        O: ValueOps<Value = V>,
    {
        let limits = &mut self.limits;
        match name {
            "-year-century" => limits.century = int(ops, value)?,
            "-century-switch" => limits.century_switch = int(ops, value)?,
            "-min-year" => limits.min_year = int(ops, value)?,
            "-max-year" => limits.max_year = int(ops, value)?,
            "-max-jdn" => limits.max_julian_day = ops.as_double(value)?,
            "-validate" => limits.validate = ops.as_bool(value)?,
            "-default-locale" => self.default_locale = ops.as_str(value).to_string(),
            "-current-locale" => self.current_locale = ops.as_str(value).to_string(),
            "-setup-tz" => self.setup_zone = ops.as_str(value).to_string(),
            "-system-tz" => self.system_zone = ops.as_str(value).to_string(),
            _ => {}
        }
        Ok(())
    }

    fn read<O, V>(&self, ops: &mut O, name: &str) -> V
    where
        O: ValueOps<Value = V>,
    {
        let limits = &self.limits;
        match name {
            "-year-century" => ops.new_int(limits.century.into()),
            "-century-switch" => ops.new_int(limits.century_switch.into()),
            "-min-year" => ops.new_int(limits.min_year.into()),
            "-max-year" => ops.new_int(limits.max_year.into()),
            "-max-jdn" => ops.new_double(limits.max_julian_day),
            "-validate" => ops.new_bool(limits.validate),
            "-default-locale" => ops.new_str(&self.default_locale),
            "-current-locale" => ops.new_str(&self.current_locale),
            "-setup-tz" => ops.new_str(&self.setup_zone),
            "-system-tz" => ops.new_str(&self.system_zone),
            _ => ops.new_str(""),
        }
    }
}

/// C's `Tcl_GetIntFromObj`, which also takes what an `unsigned int` holds.
fn int<O, V>(ops: &mut O, value: &V) -> Result<i32, CmdError>
where
    O: ValueOps<Value = V>,
{
    let wide = ops.as_int(value)?;
    i32::try_from(wide)
        .or_else(|_| u32::try_from(wide).map(u32::cast_signed))
        .map_err(|_| ValueError::IntegerOverflow.into())
}
