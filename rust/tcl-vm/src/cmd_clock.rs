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

//! The `clock` command — wall-clock readout + civil-date math, over the shared
//! [`tcl_cmd_core::clock`] core. The VM reads the current time from its host's
//! [`Clock`](tcl_platform::Clock) and passes it (plus a local-offset callback)
//! into the host-free core.

use tcl_cmd_core::clock as core_clock;
use tcl_cmd_core::clock::library_workers;
use tcl_runtime_api::Completion;
use tcl_syntax::value::{ValueError, ValueOps};

use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    register_clock(vm);
    register_library_workers(vm);
    vm.register_stock_builtin(
        "::tcl::unsupported::clock::configure",
        |_vm, args| match args {
            [option] if CONFIGURE_OPTIONS.contains(&&*option.to_str()) => ok(Value::empty()),
            [option, value] if CONFIGURE_OPTIONS.contains(&&*option.to_str()) => ok(value.clone()),
            _ => err("unsupported clock configuration option"),
        },
    );
}

/// The `::tcl::clock` ensemble where the release bootstraps one, so compiled
/// readings find the members C compiles; elsewhere the plain command. Library
/// and framework code call the fully-qualified members directly either way.
fn register_clock(vm: &mut Vm) {
    if let Some(namespace) = vm
        .actual_native_invocation_dialect()
        .ensemble_implementation_namespace(tcl_native_model::EnsembleImplementationFamily::Clock)
    {
        let subs = crate::environment::release_subcommands(
            vm.actual_native_execution_profile().name,
            "clock",
            CLOCK_SUBS,
        );
        vm.register_stock_namespace_ensemble("clock", namespace, CLOCK_MEMBERS, subs);
        return;
    }
    vm.register_stock_builtin("clock", cmd_clock);
    let members = vm
        .actual_native_invocation_dialect()
        .clock_member_commands();
    for &(member, handler) in CLOCK_MEMBERS
        .iter()
        .filter(|(member, _)| members.contains(member))
    {
        vm.register_stock_builtin(
            &tcl_syntax::naming::rooted_member_key("::tcl::clock", member),
            handler,
        );
    }
}

/// The private workers the release's script `clock.tcl` calls.
fn register_library_workers(vm: &mut Vm) {
    let dialect = vm.actual_native_invocation_dialect();
    let selected = dialect.clock_library_workers();
    let native = dialect.clock_native_workers();
    for &(name, handler) in NATIVE_WORKERS {
        if native.contains(&name) {
            vm.register_stock_builtin(name, handler);
        }
    }
    for &(name, handler) in LIBRARY_WORKERS {
        if selected.contains(&name) {
            vm.register_stock_builtin(name, handler);
        }
    }
}

/// Repinning retains user replacements and selects the release's surface.
pub(crate) fn refresh_profile(vm: &mut Vm) {
    for &(name, _) in LIBRARY_WORKERS.iter().chain(NATIVE_WORKERS) {
        let canonical = tcl_syntax::naming::unroot_rooted_key(name).unwrap_or(name);
        if vm.stock_native_identity(name).as_deref() == Some(canonical) {
            vm.remove_registered_command(canonical);
        }
    }
    refresh_clock(vm);
    register_library_workers(vm);
}

fn refresh_clock(vm: &mut Vm) {
    if vm.stock_native_identity("clock").as_deref() != Some("clock") {
        return;
    }
    for &(member, _) in CLOCK_MEMBERS {
        let target = tcl_syntax::naming::rooted_member_key("::tcl::clock", member);
        if vm.stock_native_identity(&target).as_deref()
            == tcl_syntax::naming::unroot_rooted_key(&target)
        {
            vm.remove_registered_command(
                tcl_syntax::naming::unroot_rooted_key(&target).unwrap_or(&target),
            );
        }
    }
    register_clock(vm);
    if vm
        .actual_native_invocation_dialect()
        .ensemble_implementation_namespace(tcl_native_model::EnsembleImplementationFamily::Clock)
        .is_none()
    {
        vm.retire_unused_stock_ensemble_namespace("clock");
    }
}

const CLOCK_MEMBERS: &[(&str, crate::command::BuiltinFn)] = &[
    ("add", |vm, args| member(vm, "add", args)),
    ("clicks", |vm, args| member(vm, "clicks", args)),
    ("format", |vm, args| member(vm, "format", args)),
    ("microseconds", |vm, args| member(vm, "microseconds", args)),
    ("milliseconds", |vm, args| member(vm, "milliseconds", args)),
    ("monotonic", |vm, args| member(vm, "monotonic", args)),
    ("scan", |vm, args| member(vm, "scan", args)),
    ("seconds", |vm, args| member(vm, "seconds", args)),
];

const CLOCK_SUBS: &[&str] = &[
    "add",
    "clicks",
    "format",
    "microseconds",
    "milliseconds",
    "monotonic",
    "scan",
    "seconds",
];

/// The `configure` options C 9's `clock.tcl` sets; the native clock keeps no
/// state behind them.
const CONFIGURE_OPTIONS: &[&str] = &[
    "-init-complete",
    "-clear",
    "-current-locale",
    "-default-locale",
    "-system-tz",
    "-setup-tz",
];

/// The zones `clock.tcl`'s `InitTZData` holds once C 9 has set one up, which
/// it does on the first `format`, `scan` or `add`.
const INITIAL_ZONES: &[(&str, &str)] = &[
    (":Etc/GMT", "\n\t    {-9223372036854775808 0 0 GMT}\n\t"),
    (":GMT", "\n\t    {-9223372036854775808 0 0 GMT}\n\t"),
    (":Etc/UTC", "\n\t    {-9223372036854775808 0 0 UTC}\n\t"),
    (":UTC", "\n\t    {-9223372036854775808 0 0 UTC}\n\t"),
    (":localtime", ""),
];

fn initialise_zone_table(vm: &mut Vm) {
    if vm.get_var("::tcl::clock::TZData(:localtime)").is_some() {
        return;
    }
    for (zone, table) in INITIAL_ZONES {
        let _ = vm.set_var(
            &format!("::tcl::clock::TZData({zone})"),
            Value::string(*table),
        );
    }
}

/// Dispatch an `::tcl::clock::<sub>` ensemble member by prepending `sub`.
fn member(vm: &mut Vm, sub: &str, a: &[Value]) -> Completion<Value> {
    if matches!(sub, "add" | "format" | "scan")
        && !vm
            .actual_native_invocation_dialect()
            .clock_native_workers()
            .is_empty()
    {
        initialise_zone_table(vm);
    }
    let mut args = Vec::with_capacity(a.len() + 1);
    args.push(Value::string(sub));
    args.extend_from_slice(a);
    cmd_clock(vm, &args)
}

fn cmd_clock(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let host = vm.host_rc();
    let now = core_clock::Now {
        secs: host.clock().now_secs(),
        millis: i64::try_from(host.clock().now_millis()).unwrap_or(i64::MAX),
        micros: i64::try_from(host.clock().now_micros()).unwrap_or(i64::MAX),
    };
    let grammar = vm
        .kernel_release_policy()
        .map_or_else(tcl_dialect::ClockGrammar::default, |policy| policy.clock);
    match core_clock::dispatch(vm, args, &now, host.clock(), grammar) {
        Ok(v) => ok(v),
        Err(e) => vm.cmd_error(e),
    }
}

const LIBRARY_WORKERS: &[(&str, crate::command::BuiltinFn)] = &[
    ("::tcl::clock::getenv", getenv),
    ("::tcl::clock::Oldscan", |vm, args| {
        if args.len() != 4 {
            return worker_wrong_args(
                vm,
                "tcl::clock::Oldscan",
                "stringToParse baseYear baseMonth baseDay",
            );
        }
        let grammar = vm
            .kernel_release_policy()
            .map_or_else(tcl_dialect::ClockGrammar::default, |policy| policy.clock)
            .free_scan;
        let result = library_workers::oldscan(vm, args, grammar);
        worker_result(vm, result)
    }),
    ("::tcl::clock::ConvertLocalToUTC", |vm, args| {
        if args.len() != 3 {
            return worker_wrong_args(
                vm,
                "tcl::clock::ConvertLocalToUTC",
                "dict tzdata changeover",
            );
        }
        let host = vm.host_rc();
        let result = library_workers::convert_local_to_utc(vm, args, host.clock());
        worker_result(vm, result)
    }),
    ("::tcl::clock::GetDateFields", get_date_fields),
    (
        "::tcl::clock::GetJulianDayFromEraYearMonthDay",
        |vm, args| {
            if args.len() != 2 {
                return worker_wrong_args(
                    vm,
                    "tcl::clock::GetJulianDayFromEraYearMonthDay",
                    "dict changeover",
                );
            }
            let result = library_workers::julian_day_from_era_year_month_day(vm, args);
            worker_result(vm, result)
        },
    ),
    (
        "::tcl::clock::GetJulianDayFromEraYearWeekDay",
        |vm, args| {
            if args.len() != 2 {
                return worker_wrong_args(
                    vm,
                    "tcl::clock::GetJulianDayFromEraYearWeekDay",
                    "dict changeover",
                );
            }
            let result = library_workers::julian_day_from_era_year_week_day(vm, args);
            worker_result(vm, result)
        },
    ),
    ("::tcl::clock::ParseFormatArgs", parse_format_args),
];

/// Tcl 9's workers, which name a time zone rather than carry its table.
const NATIVE_WORKERS: &[(&str, crate::command::BuiltinFn)] = &[
    ("::tcl::clock::getenv", getenv),
    ("::tcl::clock::ConvertLocalToUTC", |vm, args| {
        if args.len() != 3 {
            return worker_wrong_args(
                vm,
                "tcl::clock::ConvertLocalToUTC",
                "dict timezone changeover",
            );
        }
        let host = vm.host_rc();
        let probe = library_workers::convert_local_to_utc(
            vm,
            &[args[0].clone(), Value::empty(), args[2].clone()],
            host.clock(),
        );
        if let Err(error) = probe {
            return vm.cmd_error(error);
        }
        let table = match zone_table(vm, &args[1]) {
            Ok(table) => table,
            Err(completion) => return completion,
        };
        let result = library_workers::convert_local_to_utc(
            vm,
            &[args[0].clone(), table, args[2].clone()],
            host.clock(),
        );
        worker_result(vm, result)
    }),
    ("::tcl::clock::GetDateFields", |vm, args| {
        if args.len() != 3 {
            return worker_wrong_args(
                vm,
                "tcl::clock::GetDateFields",
                "seconds timezone changeover",
            );
        }
        let probe = core_clock::get_date_fields(
            &mut DateOps { vm },
            &[args[0].clone(), Value::empty(), args[2].clone()],
        );
        if let Err(error) = probe {
            return date_fields_error(vm, error);
        }
        let table = match zone_table(vm, &args[1]) {
            Ok(table) => table,
            Err(completion) => return completion,
        };
        date_fields_result(vm, &[args[0].clone(), table, args[2].clone()])
    }),
    (
        "::tcl::clock::GetJulianDayFromEraYearMonthDay",
        LIBRARY_WORKERS[4].1,
    ),
    (
        "::tcl::clock::GetJulianDayFromEraYearWeekDay",
        LIBRARY_WORKERS[5].1,
    ),
    ("::tcl::clock::catch", safe_catch),
];

/// C 9's `ClockGetTZData`: the table `::tcl::clock::TZData` holds for the zone.
fn zone_table(vm: &mut Vm, timezone: &Value) -> Result<Value, Completion<Value>> {
    let element = timezone.string_bytes().to_vec();
    vm.read_variable_result_bytes(b"::tcl::clock::TZData", Some(&element))
}

/// C 9's `ClockSafeCatchCmd`: `catch`, then the error state as it was.
fn safe_catch(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() || args.len() > 3 {
        return worker_wrong_args(
            vm,
            "::tcl::clock::catch",
            "script ?resultVarName? ?optionVarName?",
        );
    }
    let error_info = vm.get_var("::errorInfo");
    let error_code = vm.get_var("::errorCode");
    let saved = vm.saved_error_state();
    let level = vm.current_level();
    let body = vm.eval_value_at_level(level, &args[0]);
    let reached = vm.finish_catch(body, args.get(1), args.get(2), 0);
    if reached.code == tcl_core_types::Code::Error {
        return reached;
    }
    for (name, saved) in [("::errorInfo", error_info), ("::errorCode", error_code)] {
        if let Some(saved) = saved
            && let Err(completion) = vm.set_var(name, saved)
        {
            return completion;
        }
    }
    vm.restore_error_state(saved);
    reached
}

fn worker_wrong_args(vm: &mut Vm, fallback: &str, arguments: &str) -> Completion<Value> {
    let mut usage = vm.invoked_name_value().map_or_else(
        || fallback.as_bytes().to_vec(),
        |name| name.string_bytes().to_vec(),
    );
    usage.push(b' ');
    usage.extend_from_slice(arguments.as_bytes());
    crate::command::native_wrong_args_bytes(vm, &usage)
}

fn worker_result(vm: &mut Vm, result: Result<Value, tcl_cmd_core::CmdError>) -> Completion<Value> {
    match result {
        Ok(value) => ok(value),
        Err(error) => vm.cmd_error(error),
    }
}

fn getenv(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.len() != 1 {
        return worker_wrong_args(vm, "tcl::clock::getenv", "name");
    }
    let host = vm.host_rc();
    let result = library_workers::getenv(vm, args, &|name| host.env().get(name));
    worker_result(vm, result)
}

fn parse_format_args(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let noun = vm
        .kernel_release_policy()
        .map_or_else(tcl_dialect::ClockGrammar::default, |policy| policy.clock)
        .option_noun;
    let literals = core_clock::FormatArgumentLiterals {
        format: Value::string("%a %b %d %H:%M:%S %Z %Y"),
        locale: Value::string("C"),
        timezone: Value::empty(),
        gmt: Value::string(":GMT"),
    };
    match core_clock::parse_format_args(vm, args, &literals, noun) {
        Ok(value) => ok(value),
        Err(core_clock::FormatArgumentError::Command(error)) => vm.cmd_error(error),
        Err(core_clock::FormatArgumentError::GmtWithTimezone) => {
            vm.cmd_error(tcl_cmd_core::CmdError::with_error_code(
                "cannot use -gmt and -timezone in same call",
                "CLOCK gmtWithTimezone",
            ))
        }
    }
}

/// [`core_clock::get_date_fields`] over the VM's values, reading the host
/// zone where C would call `localtime`.
struct DateOps<'a> {
    vm: &'a mut Vm,
}

impl core_clock::NativeClockDateOps for DateOps<'_> {
    type Value = Value;
    type List = Vec<Value>;

    fn date_check(&self) -> Result<(), ValueError> {
        Ok(())
    }
    fn date_truncates_julian_day(&self) -> bool {
        self.vm
            .actual_native_invocation_dialect()
            .clock_truncated_julian_day()
    }
    fn date_wide(&mut self, value: &Value) -> Result<i64, ValueError> {
        self.vm.as_int(value)
    }
    fn date_int(&mut self, value: &Value) -> Result<i32, ValueError> {
        self.vm.as_c_int(value)
    }
    fn date_is_bignum(&mut self, _value: &Value) -> Result<bool, ValueError> {
        Ok(false)
    }
    fn date_elements(&mut self, value: &Value) -> Result<Vec<Value>, ValueError> {
        self.vm.list_elements(value)
    }
    fn date_len(&self, list: &Vec<Value>) -> Result<usize, ValueError> {
        Ok(list.len())
    }
    fn date_child(&mut self, list: &Vec<Value>, index: usize) -> Result<Value, ValueError> {
        Ok(list.get(index).cloned().unwrap_or_else(Value::empty))
    }
    fn date_index_zero(&mut self, value: &Value) -> Result<Value, ValueError> {
        Ok(self.vm.list_index(value, 0)?.unwrap_or_else(Value::empty))
    }
    fn date_result(
        &mut self,
        fields: &core_clock::C86CalendarFields,
        name: &Value,
    ) -> Result<Value, tcl_cmd_core::CmdError> {
        let literals = core_clock::DateFieldLiterals {
            keys: core_clock::C86_DATE_FIELD_KEYS
                .map(|key| Value::string(&*String::from_utf8_lossy(key))),
            ce: Value::string("CE"),
            bce: Value::string("BCE"),
        };
        let values = core_clock::c86_date_values(fields, name, &literals);
        let pairs = literals
            .keys
            .into_iter()
            .zip(values)
            .map(|(key, value)| {
                let value = match value {
                    core_clock::C86DateValue::Wide(number) => self.vm.new_int(number),
                    core_clock::C86DateValue::Int(number) => self.vm.new_int(i64::from(number)),
                    core_clock::C86DateValue::Original(value) => value,
                };
                (key, value)
            })
            .collect();
        Ok(self.vm.new_dict(pairs))
    }
    fn date_localtime(&mut self, seconds: i64) -> Result<(i32, Value), ValueError> {
        let offset = library_workers::local_offset(self.vm.host_rc().clock(), seconds);
        Ok((
            offset,
            Value::string(library_workers::c_offset_name(offset)),
        ))
    }
}

fn get_date_fields(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.len() != 3 {
        return worker_wrong_args(vm, "tcl::clock::GetDateFields", "seconds tzdata changeover");
    }
    date_fields_result(vm, args)
}

fn date_fields_result(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match core_clock::get_date_fields(&mut DateOps { vm }, args) {
        Ok(value) => ok(value),
        Err(error) => date_fields_error(vm, error),
    }
}

fn date_fields_error(vm: &mut Vm, error: core_clock::DateFieldError) -> Completion<Value> {
    match error {
        core_clock::DateFieldError::Command(error) => vm.cmd_error(error),
        core_clock::DateFieldError::BignumSeconds => vm.cmd_error(tcl_cmd_core::CmdError::new(
            "integer value too large to represent",
        )),
    }
}
