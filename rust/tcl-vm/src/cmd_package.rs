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

//! The `package` command — provided versions plus the standard-library
//! discovery protocol (`unknown` and `ifneeded`).

use std::cmp::Ordering;

use tcl_cmd_core::package::{AutoPathSources, initial_auto_path};
use tcl_dialect::{
    PackageDiagnostic, PackagePrefer, compare_versions_for as cmp_version,
    package_loader_version_matches_for, select_package_version_exact_for,
    select_package_version_for, validate_requirement_for, validate_version_for,
    version_matches_exact_for, version_satisfies_for as vsatisfies,
};
use tcl_runtime_api::{Code, Completion, FatalTail};

use crate::command::err_with_code;
use crate::interp::{PackageLoadToken, PreparedScript, Vm, err, err_wrong_args, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    provide_core_packages(vm);
    vm.register("tcl::InitAutoPath", cmd_init_auto_path);
    vm.register("package", cmd_package);
}

/// Pre-provide the core's own package entries for the release this VM is
/// pinned to, replacing whatever a previous pin left behind.
///
/// Which names exist and what version each carries is release data
/// ([`tcl_dialect::TclVersion::core_provided_packages`]), not an engine
/// constant: 8.x provides `Tcl` alone while 9.x co-provides the lowercase
/// `tcl` that `tm.tcl`'s version split reads, 8.4 provides the
/// two-component `8.4` rather than a patch level, and `TclOO` arrives at
/// 8.6 one minor version behind 9.x's.
///
/// Called again on every profile pin, so flipping 9.0 → 8.6 withdraws the
/// 9-only names instead of leaving them provided under an 8.x surface.
pub(crate) fn provide_core_packages(vm: &mut Vm) {
    // Withdraw every name *any* release pre-provides before installing this
    // one's. Derived from the same table rather than hand-listed, so a name
    // added to one release's row cannot be left behind by a re-pin.
    for version in tcl_dialect::TclVersion::ALL {
        for core in version.core_provided_packages() {
            vm.forget_package(core.name);
        }
    }
    for core in vm.runtime_version().core_provided_packages() {
        vm.provide_core_package(*core);
    }
}

/// `package`'s subcommand words, in C table order (`pkgOptions[]`,
/// `tclPkg.c`). C resolves them with `Tcl_GetIndexFromObj(…, "option", 0)`,
/// so `n` resolves to `names` while `v` and `pr` are ambiguous, and the empty
/// word — a prefix of every entry — is `ambiguous option ""`. The registry
/// removes the words the pinned release lacks (`files` before 9.0, `prefer`
/// before 8.5), which changes both the prefix verdicts and the `must be` list.
const PACKAGE_OPTIONS: &[&str] = &[
    "files",
    "forget",
    "ifneeded",
    "names",
    "prefer",
    "present",
    "provide",
    "require",
    "unknown",
    "vcompare",
    "versions",
    "vsatisfies",
];

/// `tcl::InitAutoPath` — the `auto_path` 9.1's `init.tcl` starts with.
fn cmd_init_auto_path(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if !args.is_empty() {
        return err_wrong_args("tcl::InitAutoPath");
    }
    let current = vm.get_var("::auto_path");
    if vm.is_safe() {
        return match current {
            Some(_) => ok(Value::empty()),
            None => vm
                .set_var("::auto_path", Value::empty())
                .map_or_else(|error| error, |()| ok(Value::empty())),
        };
    }
    let current = current.map(|value| value.to_str());
    let listed = vm
        .get_array_elem("::env", "TCLLIBPATH")
        .map(|value| value.to_str());
    let library = vm.get_var("::tcl_library").map(|value| value.to_str());
    let package_path = vm.get_var("::tcl_pkgPath").map(|value| value.to_str());
    let host = vm.host_rc();
    let sources = AutoPathSources {
        auto_path: current.as_deref(),
        tcllibpath: listed.as_deref(),
        library: library.as_deref(),
        executable: &host.env().current_exe().unwrap_or_default(),
        package_path: package_path.as_deref(),
    };
    let built = match initial_auto_path(&sources, vm.runtime_version(), host.env()) {
        Ok(built) => Value::string(built),
        Err(error) => return vm.cmd_error(error),
    };
    match vm.set_var("::auto_path", built.clone()) {
        Ok(()) => ok(built),
        Err(error) => error,
    }
}

fn cmd_package(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return err("wrong # args: should be \"package option ?arg ...?\"");
    };
    let options = crate::environment::release_subcommands(
        vm.command_surface_profile(),
        vm.runtime_version(),
        "package",
        PACKAGE_OPTIONS,
    );
    let word = sub.to_str();
    let sub = match tcl_cmd_core::prefix::OptionTable::abbreviating("option", options)
        .index_of(word.as_bytes())
    {
        Ok(i) => options[i],
        Err(message) => {
            return err_with_code(
                String::from_utf8_lossy(&message).into_owned(),
                &tcl_syntax::list::join_list(["TCL", "LOOKUP", "INDEX", "option", &word]),
            );
        }
    };
    match sub {
        "provide" => pkg_provide(vm, rest),
        "require" => pkg_require(vm, rest, true),
        "present" => pkg_require(vm, rest, false),
        "vsatisfies" => pkg_vsatisfies(vm, rest),
        "vcompare" => pkg_vcompare(vm, rest),
        "names" if !rest.is_empty() => err_wrong_args("package names"),
        "names" => {
            let mut names = vm.package_names();
            names.sort();
            ok(Value::list(names.into_iter().map(Value::string).collect()))
        }
        "versions" => match rest {
            [name] => ok(Value::list(
                vm.package_ifneeded_versions(&name.to_str())
                    .into_iter()
                    .map(|version| Value::string(version.to_owned()))
                    .collect(),
            )),
            _ => err("wrong # args: should be \"package versions package\""),
        },
        "ifneeded" => pkg_ifneeded(vm, rest),
        "unknown" => pkg_unknown(vm, rest),
        "forget" => {
            for name in rest {
                vm.forget_package_completely(&name.to_str());
            }
            ok(Value::empty())
        }
        "prefer" => pkg_prefer(vm, rest),
        // `package files package` (9.0): the files recorded while the
        // package's selected loaders ran.
        "files" => match rest {
            [name] => ok(Value::list(
                vm.package_files(&name.to_str())
                    .iter()
                    .map(|path| Value::string(path.as_str()))
                    .collect(),
            )),
            _ => err("wrong # args: should be \"package files package\""),
        },
        // Unreachable: every name in the release's table has an arm above.
        other => err(format!(
            "bad option \"{other}\": must be {}",
            tcl_cmd_core::prefix::choice_list(options)
        )),
    }
}

pub(crate) fn pkg_provide(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    match rest {
        [name] => ok(vm
            .package_version(&name.to_str())
            .map_or_else(Value::empty, Value::string)),
        [name, version] => {
            let name = name.to_str().to_string();
            let version = version.to_str().to_string();
            if !validate_version_for(&version, vm.runtime_version()) {
                return invalid_version(vm, &version);
            }
            if let Some(provided) = vm.package_version(&name).map(str::to_owned) {
                if cmp_version(&provided, &version, vm.runtime_version()) != Ordering::Equal {
                    return package_error(
                        vm,
                        format!(
                            "conflicting versions provided for package \"{name}\": {provided}, then {version}"
                        ),
                        PackageDiagnostic::VersionConflict,
                    );
                }
                return ok(Value::empty());
            }
            vm.provide_package(&name, &version);
            ok(Value::empty())
        }
        _ => err("wrong # args: should be \"package provide package ?version?\""),
    }
}

fn pkg_vsatisfies(vm: &Vm, rest: &[Value]) -> Completion<Value> {
    match rest {
        [version, reqs @ ..]
            if !reqs.is_empty()
                && (reqs.len() == 1 || vm.runtime_version().has_package_requirement_ranges()) =>
        {
            let v = version.to_str();
            let release = vm.runtime_version();
            if !validate_version_for(&v, release) {
                return invalid_version(vm, &v);
            }
            for requirement in reqs {
                if let Err(error) = validate_requirement_for(&requirement.to_str(), release) {
                    return invalid_requirement(vm, error);
                }
            }
            let satisfied = reqs.iter().any(|r| vsatisfies(&v, &r.to_str(), release));
            ok(Value::bool(satisfied))
        }
        _ => err("wrong # args: should be \"package vsatisfies version ?requirement ...?\""),
    }
}

fn pkg_vcompare(vm: &Vm, rest: &[Value]) -> Completion<Value> {
    match rest {
        [v1, v2] => {
            let v1 = v1.to_str();
            let release = vm.runtime_version();
            if !validate_version_for(&v1, release) {
                return invalid_version(vm, &v1);
            }
            let v2 = v2.to_str();
            if !tcl_dialect::validate_version_for(&v2, release) {
                return invalid_version(vm, &v2);
            }
            let order = cmp_version(&v1, &v2, release);
            ok(Value::int(match order {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            }))
        }
        _ => err("wrong # args: should be \"package vcompare version1 version2\""),
    }
}

fn pkg_ifneeded(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    match rest {
        [name, version] => {
            let version = version.to_str();
            if !validate_version_for(&version, vm.runtime_version()) {
                return invalid_version(vm, &version);
            }
            ok(vm
                .package_ifneeded(&name.to_str(), &version)
                .map_or_else(Value::empty, Value::string))
        }
        [name, version, script] => {
            let version = version.to_str();
            if !validate_version_for(&version, vm.runtime_version()) {
                return invalid_version(vm, &version);
            }
            vm.set_package_ifneeded(&name.to_str(), &version, &script.to_str());
            ok(Value::empty())
        }
        _ => err("wrong # args: should be \"package ifneeded package version ?script?\""),
    }
}

fn pkg_unknown(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    match rest {
        [] => ok(vm
            .package_unknown()
            .map_or_else(Value::empty, Value::string)),
        [script] => {
            let script = script.to_str().to_string();
            vm.set_package_unknown((!script.is_empty()).then_some(script));
            ok(Value::empty())
        }
        _ => err("wrong # args: should be \"package unknown ?command?\""),
    }
}

/// `package prefer`'s preference word (`tclPkg.c`): C resolves it with
/// `Tcl_GetIndexFromObj(…, "preference", 0)`, so `l`/`s` abbreviate and the
/// empty word — a prefix of both entries — is `ambiguous preference ""`.
const PACKAGE_PREFERENCES: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("preference", &["latest", "stable"]);

fn pkg_prefer(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    match rest {
        [] => ok(Value::string(preference_name(vm.package_prefer()))),
        [preference] => {
            let word = preference.to_str();
            match PACKAGE_PREFERENCES.index_of(word.as_bytes()) {
                Ok(0) => {
                    vm.prefer_latest_packages();
                    ok(Value::string(preference_name(vm.package_prefer())))
                }
                // The preference is a monotone Tcl latch: once raised to
                // latest, asking for stable succeeds but leaves it at latest.
                Ok(_) => ok(Value::string(preference_name(vm.package_prefer()))),
                Err(message) => err_with_code(
                    String::from_utf8_lossy(&message).into_owned(),
                    &tcl_syntax::list::join_list(["TCL", "LOOKUP", "INDEX", "preference", &word]),
                ),
            }
        }
        _ => err("wrong # args: should be \"package prefer ?latest|stable?\""),
    }
}

fn preference_name(preference: PackagePrefer) -> &'static str {
    match preference {
        PackagePrefer::Stable => "stable",
        PackagePrefer::Latest => "latest",
    }
}

fn pkg_require(vm: &mut Vm, rest: &[Value], discover: bool) -> Completion<Value> {
    // `-exact NAME VERSION` is the requirement `VERSION-VERSION` — the same
    // rewrite `tclPkg.c`'s `PKG_REQUIRE` arm performs, so exactness needs no
    // second comparison rule.
    let exact = rest.first().is_some_and(|v| &*v.to_str() == "-exact");
    let rest = if exact { &rest[1..] } else { rest };
    let release = vm.runtime_version();
    let one_version = !release.has_package_requirement_ranges();
    let usage = if discover {
        "package require ?-exact? package ?requirement ...?"
    } else {
        "package present ?-exact? package ?requirement ...?"
    };
    let Some((name, reqs)) = rest.split_first() else {
        return err_wrong_args(usage);
    };
    if (exact && reqs.len() != 1) || (one_version && reqs.len() > 1) {
        return err_wrong_args(usage);
    }
    let name = name.to_str();
    let requested: Vec<String> = reqs.iter().map(|r| r.to_str().to_string()).collect();
    if exact {
        if !validate_version_for(&requested[0], release) {
            return invalid_version(vm, &requested[0]);
        }
    } else {
        for requirement in &requested {
            if let Err(error) = validate_requirement_for(requirement, release) {
                return invalid_requirement(vm, error);
            }
        }
    }
    match provided_status(vm, &name, &requested, exact, release) {
        ProvidedStatus::Satisfies(version) => return ok(Value::string(version)),
        ProvidedStatus::Conflicts(version) => {
            return version_conflict(vm, &name, &version, &requested, exact);
        }
        ProvidedStatus::Absent => {}
    }
    if discover && let Some(version) = vm.package_loading_version(&name) {
        return circular_dependency(vm, &name, version, &requested, exact);
    }
    if !discover {
        // C names a first requirement that is one version, not a range.
        let version = requested
            .first()
            .filter(|requirement| validate_version_for(requirement, release))
            .map_or_else(String::new, |version| format!(" {version}"));
        let message = format!("package {name}{version} is not present");
        return match release.package_error_code(PackageDiagnostic::NotPresent) {
            Some(words) => err_with_code(
                message,
                &tcl_syntax::list::join_list(words.iter().copied().chain([&*name])),
            ),
            None => err(message),
        };
    }

    let state = RequireState {
        name: name.to_string(),
        requested,
        exact,
        release,
        phase: RequirePhase::Unknown,
    };
    // A loader already registered for a satisfying version wins before the
    // last-resort unknown callback. This is the ordinary fast path populated
    // by pkgIndex.tcl.
    let step = if let Some(loader) = state.selected_loader(vm) {
        start_loader(vm, state, loader)
    } else if let Some(prefix) = vm.package_unknown().map(str::to_owned) {
        let callback = state.unknown_callback(prefix);
        enter_phase(vm, state, &callback)
    } else {
        RequireStep::Done(cannot_find(vm, &state))
    };
    match step {
        RequireStep::Run(req) => {
            vm.pending.package = Some(*req);
            ok(Value::empty())
        }
        RequireStep::Done(completion) => completion,
    }
}

/// A `package require` whose discovery scripts run as activations on the
/// explicit stack — C's `PkgRequireCore` → `SelectPackage` →
/// `SelectPackageFinal` NRE chain — so a coroutine can suspend inside them.
pub(crate) struct RequireState {
    name: String,
    requested: Vec<String>,
    exact: bool,
    release: tcl_dialect::TclVersion,
    phase: RequirePhase,
}

enum RequirePhase {
    /// The `package unknown` callback is running.
    Unknown,
    /// The selected `package ifneeded` script is running under its
    /// circular-dependency marker.
    Loader {
        version: String,
        token: PackageLoadToken,
    },
}

/// One discovery script of a require, deferred to the explicit stack. Parked
/// in `Vm.pending.package` and drained into a package activation that runs it
/// at level #0; its completion goes back to [`finish_phase`].
pub(crate) struct PackageReq {
    pub(crate) script: crate::compiled::CompiledUnit,
    pub(crate) fatal_tail: Option<FatalTail>,
    pub(crate) state: RequireState,
}

pub(crate) enum RequireStep {
    Run(Box<PackageReq>),
    Done(Completion<Value>),
}

impl RequireState {
    fn selected_loader(&self, vm: &Vm) -> Option<SelectedLoader> {
        selected_loader(vm, &self.name, &self.requested, self.exact, self.release)
    }

    fn unknown_callback(&self, mut callback: String) -> String {
        callback.push(' ');
        callback.push_str(&tcl_syntax::list::list_element(&self.name));
        tcl_dialect::package_unknown_requirements(
            &self.requested,
            self.exact,
            self.release,
            |requirement| {
                let word = std::str::from_utf8(requirement)
                    .expect("native package requirements come from Rust strings");
                callback.push(' ');
                callback.push_str(&tcl_syntax::list::list_element(word));
            },
        );
        callback
    }
}

/// Compile a discovery script for the global namespace and defer it. A
/// script with nothing to run completes on the spot.
fn enter_phase(vm: &mut Vm, state: RequireState, script: &str) -> RequireStep {
    let completion = match vm.prepare_script_commands_in_namespace(script, "") {
        Ok(PreparedScript {
            prefix: Some(script),
            fatal_tail,
        }) => {
            return RequireStep::Run(Box::new(PackageReq {
                script,
                fatal_tail,
                state,
            }));
        }
        Ok(PreparedScript {
            prefix: None,
            fatal_tail,
        }) => fatal_tail.map_or_else(|| ok(Value::empty()), |tail| vm.raise_fatal_tail(tail)),
        Err(error) => err(error.message),
    };
    finish_phase(vm, state, completion)
}

/// Fold a completed discovery script into its require: either the next
/// script to run or the require's own completion.
pub(crate) fn finish_phase(
    vm: &mut Vm,
    state: RequireState,
    completion: Completion<Value>,
) -> RequireStep {
    match state.phase {
        RequirePhase::Unknown => after_unknown(vm, state, completion),
        RequirePhase::Loader { ref version, token } => RequireStep::Done(after_loader(
            vm,
            &state.name,
            version,
            token,
            state.requested.first().map(String::as_str),
            state.exact,
            completion,
        )),
    }
}

/// Retire a require whose coroutine was deleted while suspended in one of its
/// scripts. C unwinds it through `SelectPackageFinal` with an error, which
/// clears the marker and any version the loader had already provided.
pub(crate) fn abandon_require(vm: &mut Vm, state: &RequireState) {
    if let RequirePhase::Loader { token, .. } = state.phase {
        vm.end_package_loading(token);
        vm.forget_package(&state.name);
    }
}

fn after_unknown(vm: &mut Vm, state: RequireState, completion: Completion<Value>) -> RequireStep {
    match completion.code {
        Code::Ok => {}
        Code::Error => {
            append_loader_error_frame(vm, &completion.result.to_str(), None);
            return RequireStep::Done(completion);
        }
        _ => return RequireStep::Done(bad_return_code(vm, &completion, None)),
    }
    let legacy_order = state.release.unknown_provide_preempts_ifneeded();
    if legacy_order && let Some(completion) = provided_after_unknown(vm, &state) {
        return RequireStep::Done(completion);
    }
    if let Some(loader) = state.selected_loader(vm) {
        return start_loader(vm, state, loader);
    }
    if !legacy_order && let Some(completion) = provided_after_unknown(vm, &state) {
        return RequireStep::Done(completion);
    }
    RequireStep::Done(cannot_find(vm, &state))
}

fn provided_after_unknown(vm: &mut Vm, state: &RequireState) -> Option<Completion<Value>> {
    match provided_status(
        vm,
        &state.name,
        &state.requested,
        state.exact,
        state.release,
    ) {
        ProvidedStatus::Satisfies(version) => Some(ok(Value::string(version))),
        ProvidedStatus::Conflicts(version) => Some(version_conflict(
            vm,
            &state.name,
            &version,
            &state.requested,
            state.exact,
        )),
        ProvidedStatus::Absent => None,
    }
}

fn cannot_find(vm: &Vm, state: &RequireState) -> Completion<Value> {
    package_error(
        vm,
        format!(
            "can't find package {}{}",
            state.name,
            requirements_suffix(&state.requested, state.exact, state.release)
        ),
        PackageDiagnostic::Unfound,
    )
}

enum ProvidedStatus {
    Absent,
    Satisfies(String),
    Conflicts(String),
}

fn provided_status(
    vm: &Vm,
    name: &str,
    requirements: &[String],
    exact: bool,
    release: tcl_dialect::TclVersion,
) -> ProvidedStatus {
    let Some(version) = vm.package_version(name).map(str::to_owned) else {
        return ProvidedStatus::Absent;
    };
    if requirements_satisfied(&version, requirements, exact, release) {
        ProvidedStatus::Satisfies(version)
    } else {
        ProvidedStatus::Conflicts(version)
    }
}

/// A package diagnostic carrying the `errorCode` the pinned release sets.
fn package_error(
    vm: &Vm,
    message: impl Into<String>,
    diagnostic: PackageDiagnostic,
) -> Completion<Value> {
    match vm.runtime_version().package_error_code(diagnostic) {
        Some(words) => err_with_code(message, &tcl_syntax::list::join_list(words.iter().copied())),
        None => err(message),
    }
}

/// C's `AddRequirementsToResult`: each requirement after a space, an exact
/// one spelled `exactly V` from 8.5 (8.4 has no ranges to distinguish).
fn requirements_suffix(
    requested: &[String],
    exact: bool,
    release: tcl_dialect::TclVersion,
) -> String {
    let exactly = if exact && release.has_package_requirement_ranges() {
        "exactly "
    } else {
        ""
    };
    let mut suffix = String::new();
    for requirement in requested {
        suffix.push(' ');
        suffix.push_str(exactly);
        suffix.push_str(requirement);
    }
    suffix
}

fn version_conflict(
    vm: &Vm,
    name: &str,
    have: &str,
    requested: &[String],
    exact: bool,
) -> Completion<Value> {
    package_error(
        vm,
        format!(
            "version conflict for package \"{name}\": have {have}, need{}",
            requirements_suffix(requested, exact, vm.runtime_version())
        ),
        PackageDiagnostic::VersionConflict,
    )
}

fn invalid_version(vm: &Vm, version: &str) -> Completion<Value> {
    package_error(
        vm,
        format!("expected version number but got \"{version}\""),
        PackageDiagnostic::InvalidVersion,
    )
}

fn invalid_requirement(
    vm: &Vm,
    error: tcl_dialect::RequirementValidationError<'_>,
) -> Completion<Value> {
    match error {
        tcl_dialect::RequirementValidationError::InvalidVersion(version) => {
            invalid_version(vm, version)
        }
        tcl_dialect::RequirementValidationError::InvalidRange(requirement) => package_error(
            vm,
            format!("expected versionMin-versionMax but got \"{requirement}\""),
            PackageDiagnostic::InvalidVersionRange,
        ),
    }
}

fn circular_dependency(
    vm: &Vm,
    name: &str,
    loading_version: &str,
    requested: &[String],
    exact: bool,
) -> Completion<Value> {
    package_error(
        vm,
        format!(
            "circular package dependency: attempt to provide {name} {loading_version} requires {name}{}",
            requirements_suffix(requested, exact, vm.runtime_version())
        ),
        PackageDiagnostic::Circularity,
    )
}

struct SelectedLoader {
    version: String,
    script: String,
    index: Option<String>,
}

fn selected_loader(
    vm: &Vm,
    name: &str,
    requirements: &[String],
    exact: bool,
    release: tcl_dialect::TclVersion,
) -> Option<SelectedLoader> {
    let versions = vm.package_ifneeded_versions(name);
    let selected = if exact {
        select_package_version_exact_for(&versions, &requirements[0], release)?
    } else {
        let requirements: Vec<&str> = requirements.iter().map(String::as_str).collect();
        select_package_version_for(&versions, &requirements, vm.package_prefer(), release)?
    };
    let version = versions[selected].to_owned();
    let (script, index) = vm.package_ifneeded_with_index(name, &version)?;
    Some(SelectedLoader {
        script: script.to_owned(),
        index: index.map(str::to_owned),
        version,
    })
}

fn bad_return_code(
    vm: &mut Vm,
    completion: &Completion<Value>,
    loader: Option<(&str, &str)>,
) -> Completion<Value> {
    // A non-error completion starts a new BADRESULT error episode. Only an
    // explicit trace carried by a pending error return belongs to that error;
    // runtime frames logged while unwinding break/continue/custom codes do not.
    let pending_error = completion.code == Code::Return
        && crate::command::opt_get(&completion.options, "-code")
            .is_some_and(|value| value.as_int().is_ok_and(|code| code == 1));
    let carried = pending_error
        .then(|| crate::command::opt_get(&completion.options, "-errorinfo"))
        .flatten()
        .filter(|info| !info.to_str().is_empty());
    vm.take_error_info();
    if let Some(info) = carried {
        vm.seed_error_info(info.to_str().to_string());
    }
    if pending_error
        && let Some(stack) = crate::command::opt_get(&completion.options, "-errorstack")
    {
        vm.seed_error_stack(&stack);
    }
    let message = match loader {
        Some((name, version)) => format!(
            "attempt to provide package {name} {version} failed: bad return code: {}",
            completion.code.as_int()
        ),
        None => format!("bad return code: {}", completion.code.as_int()),
    };
    append_loader_error_frame(vm, &message, loader);
    // Keep ancillary return options, but a newly generated error episode
    // cannot inherit non-error trace metadata. Pending error returns carry it.
    let mut options = completion.options.as_list().map_or_else(
        |_| Value::list(Vec::new()),
        |items| {
            Value::list(
                items
                    .as_slice()
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .filter(|pair| {
                        pending_error
                            || !matches!(
                                &*pair[0].to_str(),
                                "-errorinfo" | "-errorstack" | "-errorline"
                            )
                    })
                    .flat_map(|pair| pair.iter().cloned())
                    .collect(),
            )
        },
    );
    let error_code = vm
        .runtime_version()
        .package_error_code(PackageDiagnostic::BadResult)
        .map_or_else(
            || "NONE".to_owned(),
            |words| tcl_syntax::list::join_list(words.iter().copied()),
        );
    for (key, value) in [
        ("-code", Value::int(1)),
        ("-level", Value::int(0)),
        ("-errorcode", Value::string(error_code)),
    ] {
        options = crate::command::with_return_option(&options, key, value);
    }
    Completion::new(Code::Error, Value::string(message), options)
}

fn append_loader_error_frame(vm: &mut Vm, message: &str, loader: Option<(&str, &str)>) {
    let frame = match loader {
        Some((name, version)) if vm.runtime_version().has_named_package_loader_error_frame() => {
            format!("\n    (\"package ifneeded {name} {version}\" script)")
        }
        Some(_) => "\n    (\"package ifneeded\" script)".to_owned(),
        None => "\n    (\"package unknown\" script)".to_owned(),
    };
    vm.seed_error_info_frame(message, &frame);
}

/// Mark the selected loader as being provided, then run its script.
fn start_loader(vm: &mut Vm, mut state: RequireState, loader: SelectedLoader) -> RequireStep {
    let token = vm.begin_package_loading(&state.name, &loader.version);
    if let Some(index) = &loader.index {
        vm.note_package_file(index);
    }
    state.phase = RequirePhase::Loader {
        version: loader.version,
        token,
    };
    enter_phase(vm, state, &loader.script)
}

/// Validate the selected loader's provided version for this Tcl release.
/// A failure clears the provided version and adds the release's loader frame
/// to `errorInfo`.
fn after_loader(
    vm: &mut Vm,
    name: &str,
    version: &str,
    token: PackageLoadToken,
    requirement: Option<&str>,
    exact: bool,
    completion: Completion<Value>,
) -> Completion<Value> {
    vm.end_package_loading(token);
    let failure = match completion.code {
        Code::Ok => match vm.package_version(name).map(str::to_owned) {
            Some(provided)
                if package_loader_version_matches_for(
                    &provided,
                    version,
                    requirement,
                    exact,
                    vm.runtime_version(),
                ) =>
            {
                return ok(Value::string(provided));
            }
            Some(provided) => package_error(
                vm,
                format!(
                    "attempt to provide package {name} {version} failed: package {name} {provided} provided instead"
                ),
                PackageDiagnostic::WrongProvide,
            ),
            None => package_error(
                vm,
                format!(
                    "attempt to provide package {name} {version} failed: no version of package {name} provided"
                ),
                PackageDiagnostic::Unprovided,
            ),
        },
        Code::Error => completion,
        _ => {
            vm.forget_package(name);
            return bad_return_code(vm, &completion, Some((name, version)));
        }
    };
    vm.forget_package(name);
    append_loader_error_frame(vm, &failure.result.to_str(), Some((name, version)));
    failure
}

fn requirements_satisfied(
    version: &str,
    requirements: &[String],
    exact: bool,
    release: tcl_dialect::TclVersion,
) -> bool {
    if requirements.is_empty() {
        true
    } else if exact {
        version_matches_exact_for(version, &requirements[0], release)
    } else {
        requirements
            .iter()
            .any(|requirement| vsatisfies(version, requirement, release))
    }
}

#[cfg(test)]
mod tests {
    use tcl_dialect::{TclVersion, version_satisfies as vsatisfies};
    use tcl_runtime_api::Code;

    use crate::interp::Vm;
    use crate::value::Value;

    fn package(vm: &mut Vm, words: &[&str]) -> tcl_runtime_api::Completion<Value> {
        let args: Vec<Value> = words.iter().map(|word| Value::string(*word)).collect();
        super::cmd_package(vm, &args)
    }

    /// The pre-provided core packages follow the pinned release, so
    /// `package require Tcl 8.5` fails under a 9.x pin exactly as `tclsh9.0`
    /// fails it (`version conflict for package "Tcl": have 9.0.4, need 8.5`).
    /// Hardcoding `9.0.4` and providing `Tcl`+`tcl` regardless of the pin
    /// would make that require wrongly *succeed*.
    ///
    /// Measured (`package provide <name>` in a fresh `tclsh`): 8.4.20 →
    /// `Tcl` = `8.4` and no `tcl`; 8.5.19 → `Tcl` = `8.5.19`; 8.6.14 →
    /// `Tcl` = `8.6.14` with `TclOO` = `1.1.0`; 9.0.4 and 9.1b0 → all four
    /// names, at the patch level and `1.3.1`.
    #[test]
    fn core_provides_follow_the_pinned_release() {
        for version in TclVersion::ALL {
            let mut vm = Vm::new();
            vm.set_runtime_version(version);
            for core in version.core_provided_packages() {
                assert_eq!(
                    vm.package_version(core.name),
                    Some(core.version),
                    "{version:?} provides {}",
                    core.name
                );
                assert_eq!(
                    vm.package_ifneeded(core.name, core.version),
                    core.ifneeded_script(),
                    "{version:?} registers {}",
                    core.name
                );
            }
            // FN guard: a name this release does not pre-provide is absent,
            // not left over from the construction-time default pin (9.0).
            if version < TclVersion::V9_0 {
                assert_eq!(vm.package_version("tcl"), None, "{version:?}");
                assert_eq!(vm.package_version("tcl::oo"), None, "{version:?}");
                assert!(vm.package_ifneeded_versions("tcl::oo").is_empty());
            }
            if version < TclVersion::V8_6 {
                assert_eq!(vm.package_version("TclOO"), None, "{version:?}");
                assert!(vm.package_ifneeded_versions("TclOO").is_empty());
            }
        }
    }

    #[test]
    fn repinning_preserves_an_explicit_core_package_loader() {
        let mut vm = Vm::new();
        vm.set_runtime_version(TclVersion::V9_0);
        vm.set_package_ifneeded("TclOO", "1.3.1", "custom");
        vm.set_runtime_version(TclVersion::V8_6);
        assert_eq!(vm.package_ifneeded_versions("TclOO"), ["1.3.1", "1.1.0"]);
        assert_eq!(vm.package_ifneeded("TclOO", "1.3.1"), Some("custom"));
        vm.set_runtime_version(TclVersion::V9_0);
        assert_eq!(vm.package_ifneeded_versions("TclOO"), ["1.3.1"]);
        assert_eq!(vm.package_ifneeded("TclOO", "1.3.1"), Some("custom"));
    }

    /// `package require Tcl 8.5` means `[8.5, 9)`: satisfied on 8.5 and 8.6,
    /// a version conflict on 8.4 and on every 9.x — the tclsh answers
    /// measured on all five reference interpreters.
    #[test]
    fn package_require_tcl_85_matches_tclsh_per_release() {
        for version in TclVersion::ALL {
            let mut vm = Vm::new();
            vm.set_runtime_version(version);
            let provided = vm
                .package_version("Tcl")
                .expect("Tcl is provided")
                .to_owned();
            let satisfied = vsatisfies(&provided, "8.5");
            assert_eq!(
                satisfied,
                matches!(version, TclVersion::V8_5 | TclVersion::V8_6),
                "{version:?}: `package require Tcl 8.5` against provided {provided}"
            );
        }
    }

    #[test]
    fn version_ranges() {
        assert!(vsatisfies("9.0", "8.5-"));
        assert!(vsatisfies("9.0", "9.0-"));
        assert!(!vsatisfies("8.4", "8.5-"));
        assert!(vsatisfies("8.6", "8.5"));
        assert!(!vsatisfies("9.0", "8.5")); // 8.5 → [8.5, 9)
        assert!(vsatisfies("8.5.2", "8.5-9.0"));
        assert!(!vsatisfies("9.0", "8.5-9.0"));
    }

    #[test]
    fn malformed_requirements_precede_an_active_loader_cycle() {
        let mut vm = Vm::new();
        let loading = vm.begin_package_loading("p", "1.0");
        let malformed = package(&mut vm, &["require", "p", "invalid"]);
        assert_eq!(malformed.code, Code::Error);
        assert_eq!(
            &*malformed.result.to_str(),
            "expected version number but got \"invalid\""
        );

        let cycle = package(&mut vm, &["require", "p", "1.0"]);
        assert_eq!(cycle.code, Code::Error);
        assert_eq!(
            &*cycle.result.to_str(),
            "circular package dependency: attempt to provide p 1.0 requires p 1.0"
        );
        vm.end_package_loading(loading);
    }

    #[test]
    fn loader_identity_is_rebuilt_when_the_release_pin_changes() {
        let mut vm = Vm::new();
        vm.set_runtime_version(TclVersion::V9_0);
        for (version, script) in [("1.2+platform", "original"), ("1.2.0+other", "replacement")] {
            assert!(package(&mut vm, &["ifneeded", "q", version, script]).is_ok());
        }
        assert_eq!(vm.package_ifneeded("q", "1.2"), Some("replacement"));
        assert_eq!(vm.package_ifneeded_versions("q"), ["1.2+platform"]);

        vm.set_runtime_version(TclVersion::V8_6);
        assert_eq!(vm.package_ifneeded("q", "1.2"), None);
        assert!(vm.package_ifneeded_versions("q").is_empty());
        assert!(package(&mut vm, &["ifneeded", "q", "1.2", "compatible"]).is_ok());
        assert_eq!(vm.package_ifneeded("q", "1.2.0"), Some("compatible"));
        assert_eq!(vm.package_ifneeded_versions("q"), ["1.2"]);

        vm.set_runtime_version(TclVersion::V9_0);
        assert_eq!(vm.package_ifneeded("q", "1.2+new"), Some("compatible"));
        assert_eq!(vm.package_ifneeded_versions("q"), ["1.2+platform"]);
    }

    #[test]
    fn package_commands_apply_the_pinned_plus_suffix_policy() {
        let mut tcl8 = Vm::new();
        tcl8.set_runtime_version(TclVersion::V8_6);
        let rejected = package(&mut tcl8, &["provide", "p", "1.2+platform"]);
        assert_eq!(rejected.code, Code::Error);
        assert_eq!(
            &*rejected.result.to_str(),
            "expected version number but got \"1.2+platform\""
        );
        assert_eq!(tcl8.package_version("p"), None);
        let rejected = package(&mut tcl8, &["ifneeded", "p", "1.2+platform", ""]);
        assert_eq!(rejected.code, Code::Error);
        assert_eq!(tcl8.package_ifneeded_versions("p"), Vec::<&str>::new());

        let mut tcl9 = Vm::new();
        tcl9.set_runtime_version(TclVersion::V9_0);
        let provided = package(&mut tcl9, &["provide", "p", "1.2+platform"]);
        assert_eq!(provided.code, Code::Ok);
        assert_eq!(tcl9.package_version("p"), Some("1.2+platform"));
        let compared = package(&mut tcl9, &["vcompare", "1.2+platform", "1.2"]);
        assert_eq!(compared.code, Code::Ok);
        assert_eq!(&*compared.result.to_str(), "0");
        let registered = package(&mut tcl9, &["ifneeded", "q", "1.2+platform", ""]);
        assert_eq!(registered.code, Code::Ok);
        assert_eq!(tcl9.package_ifneeded_versions("q"), vec!["1.2+platform"]);

        let mut exact_provider = Vm::new();
        exact_provider.set_runtime_version(TclVersion::V9_0);
        assert_eq!(
            package(&mut exact_provider, &["ifneeded", "q", "1.2+platform", ""]).code,
            Code::Ok
        );
        assert_eq!(
            package(&mut exact_provider, &["ifneeded", "q", "1.3", ""]).code,
            Code::Ok
        );
        let exact_loader = super::selected_loader(
            &exact_provider,
            "q",
            &["1.2+platform".to_owned()],
            true,
            TclVersion::V9_0,
        )
        .expect("exact Tcl 9 provider selection");
        assert_eq!(exact_loader.version, "1.2+platform");

        let mut exact = Vm::new();
        exact.set_runtime_version(TclVersion::V9_0);
        assert_eq!(package(&mut exact, &["provide", "p", "1.3"]).code, Code::Ok);
        let mismatch = package(&mut exact, &["require", "-exact", "p", "1.2+x"]);
        assert_eq!(mismatch.code, Code::Error);
        assert_eq!(
            &*mismatch.result.to_str(),
            "version conflict for package \"p\": have 1.3, need exactly 1.2+x"
        );
        let match_result = package(&mut exact, &["require", "-exact", "p", "1.3+x"]);
        assert_eq!(match_result.code, Code::Ok);
        assert_eq!(&*match_result.result.to_str(), "1.3");

        // A profile change does not rewrite package state. Lookup and
        // provider selection must nevertheless apply the new release's
        // grammar, so a Tcl 9-only provider is not selected by an 8.6 pin.
        tcl9.set_runtime_version(TclVersion::V8_6);
        assert!(super::selected_loader(&tcl9, "q", &[], false, TclVersion::V8_6).is_none());
        let conflict = package(&mut tcl9, &["require", "p", "1.2"]);
        assert_eq!(conflict.code, Code::Error);
        assert_eq!(tcl9.package_version("p"), Some("1.2+platform"));
    }
}
