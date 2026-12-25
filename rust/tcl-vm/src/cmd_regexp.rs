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

//! `regexp` and `regsub` over shared original-object command plumbing.
//! Actual C recipes retain compiled ARE artifacts, native Unicode subjects,
//! original ranges and per-match write callbacks. The VM supplies object
//! ownership and completion publication; compatibility byte APIs remain
//! separate from native cache authority.

use tcl_cmd_core::regex::{self as core_re, RegexEngine, RegexFlags, RegexpResult, RegsubError};
use tcl_dialect::TclVersion;
use tcl_runtime_api::{Code, Completion};

use crate::interp::{Vm, ok};
use crate::value::Value;

/// The `errorInfo` frame C appends when a `regsub -command` prefix fails
/// (`Tcl_RegsubObjCmd`'s `Tcl_AppendObjToErrorInfo`). tclsh 9.0.4 / 9.1b0,
/// `regsub -command {.x.} {abcxdef} error`:
///
/// ```text
/// cxd
///     while executing
/// "error cxd"
///     (-command substitution computation script)
///     invoked from within
/// "regsub -command {.x.} {abcxdef} error"
/// ```
const COMMAND_SUBST_FRAME: &str = "\n    (-command substitution computation script)";

/// The ARE engine as the shared plumbing's provider. Reused by `lsearch
/// -regexp` (`cmd_list`) and `switch -regexp` (`cmd_switch`).
pub(crate) use tcl_regex::cmd_core::AreEngine as CrateEngine;

/// Does `pattern` match anywhere in `subject` (ARE under `version`, optional
/// `-nocase`)? A small boolean helper for the bytecode `MatchesRegex`-style
/// opcode in `exec`. A search that established neither answer is an error,
/// never a `false`. A compile failure is the engine's bare detail; the caller
/// adds whatever prefix its C counterpart reports.
pub(crate) fn regexp_matches(
    pattern: &str,
    subject: &str,
    nocase: bool,
    version: TclVersion,
) -> Result<bool, String> {
    let flags = RegexFlags {
        nocase,
        ..RegexFlags::for_release(version)
    };
    let mut re = CrateEngine::compile(pattern.as_bytes(), flags)
        .map_err(|e| String::from_utf8_lossy(&e).into_owned())?;
    if let Some(matched) =
        core_re::glob_equivalent_match(pattern.as_bytes(), subject.as_bytes(), flags, version)
    {
        return Ok(matched);
    }
    let cps: Vec<i32> = subject.chars().map(|c| c as i32).collect();
    match CrateEngine::exec(&mut re, &cps, 0, false) {
        core_re::RegexpPrecision::Exact { .. } => Ok(true),
        core_re::RegexpPrecision::NoMatch => Ok(false),
        core_re::RegexpPrecision::Declined(decline) => {
            Err(String::from_utf8_lossy(decline.into_error().message_bytes()).into_owned())
        }
    }
}

/// A `regexp`/`regsub` failure as this VM's completion, keeping `TclRegError`'s
/// `REGEXP …` code and the release's `TCL OPERATION REGEXP …` codes.
pub(crate) fn regex_completion(vm: &mut Vm, error: core_re::RegexError) -> Completion<Value> {
    vm.cmd_error(error.into_cmd_error())
}

pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("regexp", cmd_regexp);
    vm.register_stock_builtin("regsub", cmd_regsub);
}

/// Jim match operators/list commands invoke the actual command on original argv.
pub(crate) fn invoke_jim_match_command(
    vm: &mut Vm,
    head: &Value,
    pattern: &Value,
    subject: &Value,
    nocase: bool,
    option_end: bool,
) -> Result<i64, Completion<Value>> {
    use tcl_syntax::value::ValueOps;
    let mut arguments = Vec::new();
    if nocase {
        arguments.push(
            Value::new_native_string_bytes(b"-nocase".as_slice()).into_native_unowned_lifetime(),
        );
    }
    if option_end {
        arguments
            .push(Value::new_native_string_bytes(b"--".as_slice()).into_native_unowned_lifetime());
    }
    arguments.push(pattern.native_lifetime_lease().into_value());
    arguments.push(subject.native_lifetime_lease().into_value());
    let completion = vm.invoke_host_original_object_vector(head, &arguments);
    if completion.code != Code::Ok {
        return Err(completion);
    }
    match vm.as_int(&completion.result) {
        Ok(value) => Ok(value),
        Err(error) if error.native_access_refusal().is_some() => {
            Err(crate::command::completion_from_cmd_error(vm, error.into()))
        }
        Err(error) => {
            let completion = crate::command::completion_from_cmd_error(vm, error.into());
            vm.publish_native_interp_completion(completion)
                .map_err(|error| crate::command::completion_from_tcl_error(vm, error))?;
            Ok(0)
        }
    }
}

pub(crate) fn invoke_jim_regexp(
    vm: &mut Vm,
    pattern: &Value,
    subject: &Value,
    nocase: bool,
) -> Result<bool, Completion<Value>> {
    let head = Value::new_native_string_bytes(b"regexp".as_slice()).into_native_unowned_lifetime();
    invoke_jim_match_command(vm, &head, pattern, subject, nocase, true).map(|eq| eq != 0)
}

fn cmd_regexp(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let version = vm.runtime_version();
    match core_re::regexp_original::<Vm, CrateEngine, Completion<Value>>(
        vm,
        args,
        version,
        |vm, name, value| vm.store_original_regex_variable(name, value).map(|_| ()),
    ) {
        Ok(RegexpResult::Inline(v)) => ok(v),
        Ok(RegexpResult::Count { count, .. }) => ok(Value::int(count)),
        Err(core_re::RegexpExecutionError::Regex(error)) => regex_completion(vm, error),
        Err(core_re::RegexpExecutionError::Assignment(completion)) => completion,
    }
}

impl core_re::NativeRegexSource for Vm {
    fn jim_regex_recipe(
        &self,
    ) -> Result<Option<tcl_syntax::native_regex::JimRegexpRecipe>, tcl_syntax::value::ValueError>
    {
        Ok(self
            .actual_native_invocation_dialect()
            .native_jim_regex_protocol())
    }

    fn jim_regex_option(
        &mut self,
        original: &Value,
        words: &'static [&'static str],
    ) -> Result<usize, tcl_cmd_core::CmdError> {
        let table =
            tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(words);
        match self.native_jim_enum_from_original_checked(
            original,
            &table,
            tcl_native_model::native_jim_enum::NativeJimEnumFlags::options(false),
            Some(b"option"),
        )? {
            Ok(index) => Ok(index),
            Err(message) => Err(
                tcl_cmd_core::CmdError::new_bytes(message.unwrap_or_default())
                    .with_native_string_result(
                        tcl_syntax::native_string::NativeStringProtocol::Jim084,
                    ),
            ),
        }
    }

    fn jim_regex_index(&mut self, original: &Value) -> Result<i32, tcl_cmd_core::CmdError> {
        tcl_cmd_core::native_jim_index::original_index(self, original)
    }

    fn regex_recipe(
        &self,
    ) -> Result<Option<tcl_syntax::native_regex::NativeRegexpRecipe>, tcl_syntax::value::ValueError>
    {
        let dialect = self.actual_native_invocation_dialect();
        if let Some(recipe) = dialect.native_regex_protocol() {
            return Ok(Some(recipe));
        }
        if dialect.native_string_protocol()
            == Some(tcl_syntax::native_string::NativeStringProtocol::Jim084)
        {
            return Ok(None);
        }
        Err(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
            "native regexp engine issuer",
        ))
    }
}
impl core_re::NativeRegexObjects<CrateEngine> for Vm {
    fn regex_cached_jim_pattern(
        &self,
        original: &Value,
        flags: u32,
    ) -> Result<
        Option<tcl_syntax::native_regex::JimRegexpArtifact<tcl_regex::cmd_core::CompiledRegex>>,
        tcl_syntax::value::ValueError,
    > {
        original.native_jim_regexp_cache(flags)
    }
    fn regex_install_jim_pattern(
        &mut self,
        original: &Value,
        flags: u32,
        program: tcl_regex::cmd_core::CompiledRegex,
    ) -> Result<
        tcl_syntax::native_regex::JimRegexpArtifact<tcl_regex::cmd_core::CompiledRegex>,
        tcl_syntax::value::ValueError,
    > {
        original.install_native_jim_regexp(flags, program)
    }

    fn regex_jim_range(
        &mut self,
        bytes: &[u8],
        matched: bool,
    ) -> Result<Value, tcl_syntax::value::ValueError> {
        use tcl_cmd_core::native_append::NativeAppendObjects;
        let protocol = tcl_syntax::native_string::NativeStringProtocol::Jim084;
        let value = Value::new_native_string_bytes(bytes.to_vec());
        if matched {
            crate::value::VmAppendObjects.set_string(
                &value,
                protocol,
                Some((
                    std::rc::Rc::from(bytes),
                    tcl_syntax::native_string::NativeStringStorageIdentity::Allocated,
                )),
                None,
                None,
            )?;
        }
        Ok(value)
    }

    fn regex_cached_pattern(
        &self,
        original: &Value,
        recipe: tcl_syntax::native_regex::NativeRegexpRecipe,
        flags: u32,
    ) -> Result<
        Option<std::rc::Rc<std::cell::RefCell<tcl_regex::cmd_core::CompiledRegex>>>,
        tcl_syntax::value::ValueError,
    > {
        original.native_regexp_cache(recipe, flags)
    }
    fn regex_cached_glob(
        &self,
        original: &Value,
        recipe: tcl_syntax::native_regex::NativeRegexpRecipe,
        flags: u32,
    ) -> Result<Option<std::rc::Rc<[u8]>>, tcl_syntax::value::ValueError> {
        original.native_regexp_glob(recipe, flags)
    }
    fn regex_install_pattern(
        &mut self,
        original: &Value,
        recipe: tcl_syntax::native_regex::NativeRegexpRecipe,
        flags: u32,
        compiled: std::rc::Rc<std::cell::RefCell<tcl_regex::cmd_core::CompiledRegex>>,
    ) -> Result<(), tcl_syntax::value::ValueError> {
        original.install_native_regexp(recipe, flags, compiled)
    }
    fn regex_range_value(
        &mut self,
        range: tcl_syntax::native_regex::NativeRegexpRange,
    ) -> Result<Value, tcl_syntax::value::ValueError> {
        use tcl_cmd_core::native_append::NativeAppendObjects;
        use tcl_syntax::native_regex::NativeRegexpRange;
        let dialect = self.actual_native_invocation_dialect();
        let protocol = dialect.native_string_protocol().ok_or(
            tcl_syntax::value::ValueError::CommandProtocolUnavailable("native regexp range issuer"),
        )?;
        match range {
            NativeRegexpRange::Empty => Ok(Value::new_native_string_bytes(b"".as_slice())),
            NativeRegexpRange::Unicode(units) => {
                Value::from_native_unicode_units(std::rc::Rc::from(units), dialect)
            }
            NativeRegexpRange::Bytes { bytes, count } => {
                let bytes: std::rc::Rc<[u8]> = std::rc::Rc::from(bytes);
                let value = Value::new_native_string_bytes(std::rc::Rc::clone(&bytes));
                crate::value::VmAppendObjects.set_string(
                    &value,
                    protocol,
                    Some((
                        bytes,
                        tcl_syntax::native_string::NativeStringStorageIdentity::Allocated,
                    )),
                    Some(count),
                    None,
                )?;
                Ok(value)
            }
        }
    }
}

impl core_re::NativeRegsubObjects for Vm {
    type Object = Value;
    type Error = Completion<Value>;
    fn regex_jim_bytes(
        &mut self,
        bytes: &[u8],
        string_primary: bool,
    ) -> Result<Value, tcl_syntax::value::ValueError> {
        <Self as core_re::NativeRegexObjects<CrateEngine>>::regex_jim_range(
            self,
            bytes,
            string_primary,
        )
    }
    fn regex_result_bytes(&mut self) -> Result<std::rc::Rc<[u8]>, tcl_syntax::value::ValueError> {
        use tcl_syntax::value::ValueOps;
        let current =
            self.with_native_interp_result(|value| value.native_lifetime_lease().into_value())?;
        self.native_string_bytes(&current)
    }
    fn regex_object<'a>(&self, value: &'a Value) -> &'a Value {
        value
    }
    fn regex_borrow(&self, value: &Value) -> Value {
        value.native_lifetime_lease().into_value()
    }
    fn regex_duplicate(&mut self, value: &Value) -> Result<Value, tcl_syntax::value::ValueError> {
        value.check_native_header()?;
        let protocol = self.actual_native_string_protocol().ok_or(
            tcl_syntax::value::ValueError::CommandProtocolUnavailable("actual regsub duplicate"),
        )?;
        Ok(value.duplicate_native_object_in(protocol))
    }
    fn regex_members(
        &mut self,
        value: &Value,
    ) -> Result<Vec<Value>, tcl_syntax::value::ValueError> {
        let protocol = self.object_protocol().ok_or(
            tcl_syntax::value::ValueError::CommandProtocolUnavailable("actual regsub prefix List"),
        )?;
        self.native_object_list_elements_in(value, protocol)
            .map(|members| {
                members
                    .iter()
                    .map(|member| member.native_lifetime_lease().into_value())
                    .collect()
            })
    }
    fn regex_unicode(&mut self, units: &[u32]) -> Result<Value, tcl_syntax::value::ValueError> {
        Value::from_native_unicode_units(
            std::rc::Rc::from(units),
            self.actual_native_invocation_dialect(),
        )
    }
    fn regex_append_unicode(
        &mut self,
        result: &Value,
        units: &[u32],
    ) -> Result<(), tcl_syntax::value::ValueError> {
        let protocol = self
            .actual_native_invocation_dialect()
            .native_object_append_protocol(None)
            .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "actual regsub Unicode append",
            ))?;
        tcl_cmd_core::native_append::append_unicode_units(
            &crate::value::VmAppendObjects,
            protocol.recipe(),
            result,
            units,
        )
    }
    fn regex_append_current_result(
        &mut self,
        result: &mut Value,
    ) -> Result<(), tcl_syntax::value::ValueError> {
        let protocol = self
            .actual_native_invocation_dialect()
            .native_object_append_protocol(None)
            .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "actual regsub object append",
            ))?;
        let current =
            self.with_native_interp_result(|value| value.native_lifetime_lease().into_value())?;
        *result = tcl_cmd_core::native_append::append_object(
            &crate::value::VmAppendObjects,
            protocol.recipe(),
            Some(result),
            &current,
        )?
        .into_value();
        Ok(())
    }
    fn regex_eval(&mut self, prefix: &Value, arguments: &[Value]) -> Result<(), Completion<Value>> {
        let mut call = self
            .regex_members(prefix)
            .map_err(|error| crate::command::completion_from_cmd_error(self, error.into()))?;
        call.extend(
            arguments
                .iter()
                .map(|value| value.native_lifetime_lease().into_value()),
        );
        let (head, rest) = call.split_first().expect("validated prefix");
        let completion = self.invoke_command_value_at(
            self.current_ns_id(),
            head,
            rest,
            &[],
            tcl_registry::command_lookup::CommandLookupOrigin::Ordinary,
        );
        if completion.code == Code::Ok {
            return Ok(());
        }
        // C's `Tcl_EvalObjv` logs the command it ran.
        if completion.code == Code::Error {
            let text = Value::list(call).string_bytes();
            let message = completion.result.string_bytes();
            self.clear_error_logged();
            self.log_command_info(&*text, &*message, 0);
        }
        Err(completion)
    }
    fn regex_reset_result(&mut self) -> Result<(), tcl_syntax::value::ValueError> {
        self.reset_native_jim_result()
    }
}

fn cmd_regsub(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let version = vm.runtime_version();
    if vm
        .actual_native_invocation_dialect()
        .native_jim_regex_protocol()
        .is_some()
    {
        return match core_re::regsub_jim_original::<Vm, CrateEngine>(vm, args, version) {
            Ok(result) => {
                if let Some(target) = result.target {
                    match vm.store_original_regex_variable(target, result.result) {
                        Ok(_) => ok(Value::int(result.count)),
                        Err(completion) => completion,
                    }
                } else {
                    ok(result.result)
                }
            }
            Err(RegsubError::Regex(error)) => regex_completion(vm, error),
            Err(RegsubError::Eval(completion)) => completion,
        };
    }
    let prepared = match core_re::regsub_prepare_original(vm, args, version) {
        Ok(prepared) => prepared,
        Err(error) => return regex_completion(vm, error),
    };
    if prepared.is_native() {
        return match core_re::regsub_native_original::<Vm, CrateEngine>(vm, &prepared) {
            Ok(result) => {
                if let Some(target) = result.target {
                    if let Err(completion) = vm.store_original_regex_variable(target, result.result)
                    {
                        return completion;
                    }
                    ok(Value::int(result.count))
                } else {
                    ok(result.result)
                }
            }
            Err(RegsubError::Regex(error)) => regex_completion(vm, error),
            Err(RegsubError::Eval(completion)) => {
                if completion.code == Code::Error {
                    vm.seed_error_info_frame(completion.result.string_bytes(), COMMAND_SUBST_FRAME);
                }
                completion
            }
        };
    }
    let outcome =
        core_re::regsub_eval_original::<CrateEngine, Completion<Value>, _>(&prepared, |words| {
            let _ = words;
            Err(vm.refuse_host_command("native regsub command plan was not selected".into()))
        });
    let core_re::OriginalRegsubResult {
        text,
        count,
        target,
    } = match outcome {
        Ok(r) => r,
        Err(RegsubError::Regex(error)) => return regex_completion(vm, error),
        Err(RegsubError::Eval(completion)) => {
            // C adds the context frame only for a genuine error; a
            // `break`/`continue`/custom code from the prefix propagates
            // untouched (tclsh 9.0.4: `proc q args {return -code continue}`,
            // `catch {regsub -command {.x.} abcxdef q}` → 4, `::errorInfo`
            // never set).
            if completion.code == Code::Error {
                vm.seed_error_info_frame(completion.result.string_bytes(), COMMAND_SUBST_FRAME);
            }
            return completion;
        }
    };
    let result = Value::from_string_bytes(text);
    match target {
        Some(name) => {
            if let Err(c) = vm.store_original_regex_variable(name, result) {
                return c;
            }
            ok(Value::int(count))
        }
        None => ok(result),
    }
}
