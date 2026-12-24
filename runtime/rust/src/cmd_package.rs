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

//! `package` — the package database. C ref `tclPkg.c`.
//!
//! Holds the provided-version map, the `ifneeded` load scripts, and the
//! `unknown` handler. `require` returns a provided package's version (checking
//! the requirements), else tries an `ifneeded` script and invokes the
//! `unknown` handler to discover further loaders before retrying. The
//! library's pure-Tcl autoloader reads through the VFS. Version requirements
//! follow TIP 268 (`min-`, `min-max`, bare `min` = same major), verified vs
//! tclsh 9.0. The core `tcl`/`Tcl` packages are pre-provided at interp start
//! (as C does before sourcing `init.tcl`).

use std::borrow::Cow;
use std::collections::BTreeMap;

use tcl_cmd_core::package::{initial_auto_path, AutoPathSources, PackageLoaders};
use tcl_dialect::{
    compare_versions_for, package_loader_version_matches_for, package_unknown_requirements,
    select_package_version_exact_for, select_package_version_for, validate_requirement_for,
    validate_version_for, version_matches_exact_for, version_satisfies_for, PackageDiagnostic,
    PackagePrefer, TclVersion,
};

use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::TclObj;

/// The interpreter's package database.
#[derive(Default)]
pub struct PackageState {
    /// `package provide` — package name → version.
    provided: BTreeMap<Vec<u8>, Vec<u8>>,
    /// `package ifneeded` — name → version → loader, so forgetting or
    /// selecting one package touches only its own loaders.
    ifneeded: BTreeMap<Vec<u8>, PackageLoaders<Loader>>,
    preference: PackagePrefer,
    /// `package unknown` — the handler command prefix.
    unknown: Vec<u8>,
    /// Selected loaders that are running, innermost last. A file read by
    /// `source` is recorded for the last one's package.
    loading: Vec<LoadingPackage>,
    /// Files recorded for each package while its loader ran (`package files`).
    files: BTreeMap<Vec<u8>, Vec<Vec<u8>>>,
}

/// A `package ifneeded` script and the script file that registered it, which
/// `package files` reports first when the loader is selected.
#[derive(Clone)]
struct Loader {
    script: Vec<u8>,
    index: Option<Vec<u8>>,
}

/// One running `package ifneeded` loader.
struct LoadingPackage {
    name: Vec<u8>,
    /// The version being loaded, which makes a nested `package require` a
    /// circular dependency. `package forget` clears it, as C drops the record.
    version: Option<Vec<u8>>,
}

impl PackageState {
    /// A fresh database with `version`'s core packages pre-provided (what C
    /// registers before `init.tcl` runs).
    #[must_use]
    pub fn with_core(version: TclVersion) -> PackageState {
        let mut p = PackageState::default();
        p.provide_core(version);
        p
    }

    pub(crate) fn prefer_latest(&mut self) {
        self.preference = PackagePrefer::Latest;
    }

    pub(crate) fn repin_loaders(&mut self, version: TclVersion) {
        for loaders in self.ifneeded.values_mut() {
            loaders.repin(version);
        }
    }

    /// Install the core packages a bare interpreter of `version` pre-provides,
    /// withdrawing whatever a previous pin left behind.
    ///
    /// Which names exist and what version each carries is release data
    /// ([`TclVersion::core_provided_packages`]), not a runtime constant:
    /// `tclsh8.6` provides `Tcl` and `TclOO 1.1.0` and neither lowercase
    /// spelling, while `tclsh9.0` provides all four at `9.0.4`/`1.3.1`, and
    /// `tclsh8.4` provides only `Tcl` at the two-component `8.4`. Freezing
    /// that at 9.0's answer made `package require Tcl 8.5` succeed under an
    /// 8.x pin, where real `tclsh8.4` raises a version conflict (ledger
    /// row B4).
    ///
    /// C also registers `ifneeded` entries for the `TclOO` names at their
    /// provided version (its `initScript`), so they show up in
    /// `package versions` (oo-0.9).
    pub(crate) fn provide_core(&mut self, version: TclVersion) {
        // Derived from the same table rather than hand-listed, so a name added
        // to one release's row cannot be left behind by a re-pin.
        for stale in TclVersion::ALL {
            for core in stale.core_provided_packages() {
                self.forget(core.name.as_bytes());
            }
        }
        for core in version.core_provided_packages() {
            let (name, provided) = (core.name.as_bytes(), core.version.as_bytes());
            self.provided.insert(name.to_vec(), provided.to_vec());
            if let Some(script) = core.ifneeded_script() {
                self.ifneeded
                    .entry(name.to_vec())
                    .or_default()
                    .register_bootstrap(
                        core.version,
                        Loader {
                            script: script.as_bytes().to_vec(),
                            index: None,
                        },
                        version,
                    );
            }
        }
    }

    /// Withdraw a package's provided version and every loader registered for it.
    fn forget(&mut self, name: &[u8]) {
        self.provided.remove(name);
        self.ifneeded.remove(name);
        self.files.remove(name);
        for loading in &mut self.loading {
            if loading.name == name {
                loading.version = None;
            }
        }
    }

    /// The version of `name` whose loader is running.
    fn loading_version(&self, name: &[u8]) -> Option<&[u8]> {
        self.loading
            .iter()
            .rev()
            .find(|loading| loading.name == name)?
            .version
            .as_deref()
    }

    /// Record a file read for the innermost running loader's package, as C's
    /// `TclPkgFileSeen` does. Outside a loader nothing is recorded.
    fn note_file(&mut self, path: &[u8]) {
        if let Some(owner) = self.loading.last() {
            self.files
                .entry(owner.name.clone())
                .or_default()
                .push(path.to_vec());
        }
    }
}

/// Record a file `source` has read, unless it was sourced with `-nopkg`.
pub(crate) fn note_package_file(interp: &Interp, path: &[u8]) {
    interp.packages.borrow_mut().note_file(path);
}

/// Register `package`.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"package", package_cmd);
    interp.register_builtin(b"::tcl::InitAutoPath", init_auto_path_cmd);
}

/// `tcl::InitAutoPath` — the `auto_path` 9.1's `init.tcl` starts with.
fn init_auto_path_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 1 {
        return interp.wrong_args(b"tcl::InitAutoPath");
    }
    let text = |object: *mut TclObj| String::from_utf8_lossy(&obj_bytes(object)).into_owned();
    let current = interp.var_get(b"::auto_path").map(text);
    let built = if interp.is_safe() {
        interp.set_result_bytes(b"");
        if current.is_some() {
            return Code::Ok;
        }
        String::new()
    } else {
        let listed = interp.var_get_elem(b"::env", b"TCLLIBPATH").map(text);
        let library = interp.var_get(b"::tcl_library").map(text);
        let package_path = interp.var_get(b"::tcl_pkgPath").map(text);
        let host = interp.host();
        let sources = AutoPathSources {
            auto_path: current.as_deref(),
            tcllibpath: listed.as_deref(),
            library: library.as_deref(),
            executable: &host.env().current_exe().unwrap_or_default(),
            package_path: package_path.as_deref(),
        };
        match initial_auto_path(&sources, interp.runtime_version(), host.env()) {
            Ok(built) => built,
            Err(error) => return interp.report_cmd_error(error),
        }
    };
    let value = crate::obj::new_string_bytes(built.as_bytes());
    if let Err(error) = interp.var_set(b"::auto_path", value) {
        crate::interp::drop_fresh(value);
        return crate::builtins::var_error(interp, b"::auto_path", error);
    }
    interp.set_result_bytes(built.as_bytes());
    Code::Ok
}

/// `package`'s subcommand words, in C table order (`pkgOptions[]`,
/// `tclPkg.c`). C resolves them with `Tcl_GetIndexFromObj(…, "option", 0)`,
/// so `n` resolves to `names` while `v` and `pr` are ambiguous, and the empty
/// word — a prefix of every entry — is `ambiguous option ""`. The registry
/// removes the words the pinned release lacks (`files` before 9.0, `prefer`
/// before 8.5), which changes both the prefix verdicts and the `must be` list.
const PACKAGE_OPTIONS: &[&[u8]] = &[
    b"files",
    b"forget",
    b"ifneeded",
    b"names",
    b"prefer",
    b"present",
    b"provide",
    b"require",
    b"unknown",
    b"vcompare",
    b"versions",
    b"vsatisfies",
];

fn package_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"package subcommand ?arg ...?");
    }
    let options = crate::environment::release_subcommands(
        interp.dialect_profile(),
        interp.runtime_version(),
        "package",
        PACKAGE_OPTIONS,
    );
    let word = obj_bytes(argv[1]);
    let sub = match tcl_cmd_core::prefix::OptionTable::abbreviating("option", options)
        .index_of(&word)
    {
        Ok(i) => options[i],
        Err(message) => {
            let code =
                crate::interp::error_code_list(&[b"TCL", b"LOOKUP", b"INDEX", b"option", &word]);
            return interp.error_with_code(&message, &code);
        }
    };
    match sub {
        b"provide" => provide(interp, argv),
        b"require" => require(interp, argv),
        b"present" => present(interp, argv),
        b"ifneeded" => ifneeded(interp, argv),
        b"unknown" => unknown(interp, argv),
        b"names" => names(interp, argv),
        b"versions" => versions(interp, argv),
        b"vsatisfies" => vsatisfies_cmd(interp, argv),
        b"vcompare" => vcompare_cmd(interp, argv),
        b"forget" => forget(interp, argv),
        b"files" => files(interp, argv),
        // `prefer`, the table's last word.
        _ => prefer(interp, argv),
    }
}

/// `package prefer`'s words, read by `Tcl_GetIndexFromObj(…, "preference", 0)`.
const PREFERENCES: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("preference", &["latest", "stable"]);

/// `package prefer ?latest|stable?`. Once `latest` is chosen, asking for
/// `stable` leaves it.
fn prefer(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    match argv {
        [_, _] => {}
        [_, _, preference] => match PREFERENCES.index_of_cmd(&obj_bytes(*preference)) {
            Ok(0) => interp.packages.borrow_mut().prefer_latest(),
            Ok(_) => {}
            Err(error) => return interp.report_cmd_error(error),
        },
        _ => return interp.wrong_args(b"package prefer ?latest|stable?"),
    }
    let preference = interp.packages.borrow().preference;
    interp.set_result_bytes(match preference {
        PackagePrefer::Stable => b"stable",
        PackagePrefer::Latest => b"latest",
    });
    Code::Ok
}

/// `package provide name ?version?`.
fn provide(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    match argv.len() {
        3 => {
            let name = obj_bytes(argv[2]);
            let v = interp
                .packages
                .borrow()
                .provided
                .get(&name)
                .cloned()
                .unwrap_or_default();
            interp.set_result_bytes(&v);
            Code::Ok
        }
        // The command answers empty; the shared step leaves the result to
        // its caller.
        4 => match provide_package(interp, &obj_bytes(argv[2]), &obj_bytes(argv[3])) {
            Code::Ok => {
                interp.set_result_bytes(b"");
                Code::Ok
            }
            refused => refused,
        },
        _ => interp.wrong_args(b"package provide package ?version?"),
    }
}

/// `package provide name version`, and `Tcl_PkgProvideEx`: the version is
/// validated for the release the interpreter emulates, and one already provided
/// at another version is refused with Tcl's error. A package provided leaves
/// the interpreter's result as the caller had it, as C Tcl's
/// `Tcl_PkgProvideEx` does; the `package provide` command empties it itself.
pub(crate) fn provide_package(interp: &mut Interp, name: &[u8], version: &[u8]) -> Code {
    if !valid_version(version, interp.runtime_version()) {
        return invalid_version(interp, version);
    }
    let existing = interp.packages.borrow().provided.get(name).cloned();
    if let Some(existing) = existing {
        if compare_versions(&existing, version, interp.runtime_version())
            != core::cmp::Ordering::Equal
        {
            let mut message = b"conflicting versions provided for package \"".to_vec();
            message.extend_from_slice(name);
            message.extend_from_slice(b"\": ");
            message.extend_from_slice(&existing);
            message.extend_from_slice(b", then ");
            message.extend_from_slice(version);
            return package_error(interp, &message, PackageDiagnostic::VersionConflict);
        }
        return Code::Ok;
    }
    interp
        .packages
        .borrow_mut()
        .provided
        .insert(name.to_vec(), version.to_vec());
    Code::Ok
}

/// `package require ?-exact? name ?requirement ...?`.
fn require(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    package_lookup(interp, argv, true)
}

/// `package present ?-exact? name ?requirement ...?` — like require, no loading.
fn present(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    package_lookup(interp, argv, false)
}

fn package_lookup(interp: &mut Interp, argv: &[*mut TclObj], load: bool) -> Code {
    let mut index = 2;
    let exact = argv
        .get(index)
        .is_some_and(|&arg| obj_bytes(arg).as_slice() == b"-exact");
    if exact {
        index += 1;
    }
    let release = interp.runtime_version();
    let one_version = !release.has_package_requirement_ranges();
    let usage: &[u8] = if load {
        b"package require ?-exact? package ?requirement ...?"
    } else {
        b"package present ?-exact? package ?requirement ...?"
    };
    let Some(&name_obj) = argv.get(index) else {
        return interp.wrong_args(usage);
    };
    let requirement_args = &argv[index + 1..];
    if (exact && requirement_args.len() != 1) || (one_version && requirement_args.len() > 1) {
        return interp.wrong_args(usage);
    }
    let requirements: Vec<Vec<u8>> = requirement_args.iter().map(|&arg| obj_bytes(arg)).collect();
    if exact {
        if !valid_version(&requirements[0], release) {
            return invalid_version(interp, &requirements[0]);
        }
    } else {
        for requirement in &requirements {
            if let Some(error) = invalid_requirement_kind(requirement, release) {
                return invalid_requirement(interp, error);
            }
        }
    }
    let name = obj_bytes(name_obj);
    match check_provided(interp, &name, exact, &requirements) {
        Some(Ok(version)) => {
            interp.set_result_bytes(&version);
            return Code::Ok;
        }
        Some(Err(code)) => return code,
        None if !load => {
            let mut message = b"package ".to_vec();
            message.extend_from_slice(&name);
            // C names a first requirement that is one version, not a range.
            if let Some(version) = requirements.first().filter(|r| valid_version(r, release)) {
                message.push(b' ');
                message.extend_from_slice(version);
            }
            message.extend_from_slice(b" is not present");
            return match release.package_error_code(PackageDiagnostic::NotPresent) {
                Some(words) => {
                    let mut code: Vec<&[u8]> = words.iter().map(|word| word.as_bytes()).collect();
                    code.push(&name);
                    interp.error_with_code(&message, &crate::interp::error_code_list(&code))
                }
                None => interp.set_error(&message),
            };
        }
        None => {}
    }
    require_unprovided(interp, &name, exact, &requirements, release)
}

enum DiscoveredPackage {
    Provided(Vec<u8>),
    Loader(Vec<u8>, Loader),
}

fn require_unprovided(
    interp: &mut Interp,
    name: &[u8],
    exact: bool,
    requirements: &[Vec<u8>],
    release: TclVersion,
) -> Code {
    let loading = interp
        .packages
        .borrow()
        .loading_version(name)
        .map(<[u8]>::to_vec);
    if let Some(version) = loading {
        let mut message = b"circular package dependency: attempt to provide ".to_vec();
        message.extend_from_slice(name);
        message.push(b' ');
        message.extend_from_slice(&version);
        message.extend_from_slice(b" requires ");
        message.extend_from_slice(name);
        append_requirements(&mut message, exact, requirements, release);
        return package_error(interp, &message, PackageDiagnostic::Circularity);
    }
    let initial = best_ifneeded(
        &interp.packages.borrow(),
        name,
        exact,
        requirements,
        release,
    );
    if let Some((version, loader)) = initial {
        return run_loader(interp, name, &version, &loader, exact, requirements);
    }
    let mut handler = interp.packages.borrow().unknown.clone();
    if !handler.is_empty() {
        handler.push(b' ');
        tcl_syntax::list::append_list_element(&mut handler, name, false);
        package_unknown_requirements(requirements, exact, release, |requirement| {
            handler.push(b' ');
            tcl_syntax::list::append_list_element(&mut handler, requirement, false);
        });
        let code = interp.eval_uplevel(0, &handler);
        if code != Code::Ok {
            if code != Code::Error {
                let message = format!("bad return code: {}", code.as_int());
                package_error(interp, message.as_bytes(), PackageDiagnostic::BadResult);
            }
            interp.append_frame_noline(b"\"package unknown\" script");
            return Code::Error;
        }
        let discovered = {
            let packages = interp.packages.borrow();
            let provided = || {
                packages
                    .provided
                    .get(name)
                    .cloned()
                    .map(DiscoveredPackage::Provided)
            };
            let loader = || {
                best_ifneeded(&packages, name, exact, requirements, release)
                    .map(|(version, loader)| DiscoveredPackage::Loader(version, loader))
            };
            if release.unknown_provide_preempts_ifneeded() {
                provided().or_else(loader)
            } else {
                loader().or_else(provided)
            }
        };
        match discovered {
            Some(DiscoveredPackage::Provided(version)) => {
                return match satisfy_provided(interp, name, version, exact, requirements) {
                    Ok(version) => {
                        interp.set_result_bytes(&version);
                        Code::Ok
                    }
                    Err(code) => code,
                };
            }
            Some(DiscoveredPackage::Loader(version, loader)) => {
                return run_loader(interp, name, &version, &loader, exact, requirements);
            }
            None => {}
        }
    }
    let mut message = b"can't find package ".to_vec();
    message.extend_from_slice(name);
    append_requirements(&mut message, exact, requirements, release);
    package_error(interp, &message, PackageDiagnostic::Unfound)
}

fn run_loader(
    interp: &mut Interp,
    name: &[u8],
    version: &[u8],
    loader: &Loader,
    exact: bool,
    requirements: &[Vec<u8>],
) -> Code {
    {
        let mut packages = interp.packages.borrow_mut();
        packages.loading.push(LoadingPackage {
            name: name.to_vec(),
            version: Some(version.to_vec()),
        });
        if let Some(index) = &loader.index {
            packages.note_file(index);
        }
    }
    let code = interp.eval_uplevel(0, &loader.script);
    interp.packages.borrow_mut().loading.pop();
    if code == Code::Ok {
        return finish_ifneeded(interp, name, version, exact, requirements);
    }

    interp.packages.borrow_mut().provided.remove(name);
    if code == Code::Error {
        append_loader_error_frame(interp, name, version);
        return Code::Error;
    }
    let mut message = b"attempt to provide package ".to_vec();
    message.extend_from_slice(name);
    message.push(b' ');
    message.extend_from_slice(version);
    message.extend_from_slice(format!(" failed: bad return code: {}", code.as_int()).as_bytes());
    package_loader_error(
        interp,
        name,
        version,
        &message,
        PackageDiagnostic::BadResult,
    )
}

/// Complete a successful `package ifneeded` script under release policy.
fn finish_ifneeded(
    interp: &mut Interp,
    name: &[u8],
    selected: &[u8],
    exact: bool,
    requirements: &[Vec<u8>],
) -> Code {
    let release = interp.runtime_version();
    let provided = interp.packages.borrow().provided.get(name).cloned();
    let Some(provided) = provided else {
        let mut message = b"attempt to provide package ".to_vec();
        message.extend_from_slice(name);
        message.push(b' ');
        message.extend_from_slice(selected);
        message.extend_from_slice(b" failed: no version of package ");
        message.extend_from_slice(name);
        message.extend_from_slice(b" provided");
        return package_loader_error(
            interp,
            name,
            selected,
            &message,
            PackageDiagnostic::Unprovided,
        );
    };
    // 8.4 permits at most one requirement; later releases compare only the
    // selected version. `version_text` borrows validated ASCII spellings.
    let requirement = requirements.first().map(|r| version_text(r));
    if !package_loader_version_matches_for(
        &version_text(&provided),
        &version_text(selected),
        requirement.as_deref(),
        exact,
        release,
    ) {
        let mut message = b"attempt to provide package ".to_vec();
        message.extend_from_slice(name);
        message.push(b' ');
        message.extend_from_slice(selected);
        message.extend_from_slice(b" failed: package ");
        message.extend_from_slice(name);
        message.push(b' ');
        message.extend_from_slice(&provided);
        message.extend_from_slice(b" provided instead");
        interp.packages.borrow_mut().provided.remove(name);
        return package_loader_error(
            interp,
            name,
            selected,
            &message,
            PackageDiagnostic::WrongProvide,
        );
    }
    interp.set_result_bytes(&provided);
    Code::Ok
}

/// Report a successful loader's provide failure and append Tcl's loader frame.
fn package_loader_error(
    interp: &mut Interp,
    name: &[u8],
    selected: &[u8],
    message: &[u8],
    diagnostic: PackageDiagnostic,
) -> Code {
    let code = package_error(interp, message, diagnostic);
    append_loader_error_frame(interp, name, selected);
    code
}

fn append_loader_error_frame(interp: &mut Interp, name: &[u8], selected: &[u8]) {
    let mut frame = b"\"package ifneeded".to_vec();
    if interp
        .runtime_version()
        .has_named_package_loader_error_frame()
    {
        frame.push(b' ');
        frame.extend_from_slice(name);
        frame.push(b' ');
        frame.extend_from_slice(selected);
    }
    frame.extend_from_slice(b"\" script");
    interp.append_frame_noline(&frame);
}

/// C's `AddRequirementsToResult`: each requirement after a space, an exact
/// one spelled `exactly V` from 8.5 (8.4 has no ranges to distinguish).
fn append_requirements(
    message: &mut Vec<u8>,
    exact: bool,
    requirements: &[Vec<u8>],
    release: TclVersion,
) {
    for requirement in requirements {
        message.push(b' ');
        if exact && release.has_package_requirement_ranges() {
            message.extend_from_slice(b"exactly ");
        }
        message.extend_from_slice(requirement);
    }
}

/// A package diagnostic carrying the `errorCode` the pinned release sets.
fn package_error(interp: &mut Interp, message: &[u8], diagnostic: PackageDiagnostic) -> Code {
    match interp.runtime_version().package_error_code(diagnostic) {
        Some(words) => {
            let code: Vec<&[u8]> = words.iter().map(|word| word.as_bytes()).collect();
            interp.error_with_code(message, &crate::interp::error_code_list(&code))
        }
        None => interp.set_error(message),
    }
}

/// The highest `ifneeded` version of `name` satisfying the requirements (for
/// `-exact`, an equivalent version) and a copy of its loader, which the loader
/// may forget while it runs.
fn best_ifneeded(
    packages: &PackageState,
    name: &[u8],
    exact: bool,
    requirements: &[Vec<u8>],
    release: TclVersion,
) -> Option<(Vec<u8>, Loader)> {
    let loaders = packages.ifneeded.get(name)?;
    let candidates: Vec<(&str, &Loader)> = loaders.iter().collect();
    let versions: Vec<&str> = candidates.iter().map(|&(version, _)| version).collect();
    let selected = if exact {
        select_package_version_exact_for(&versions, &version_text(&requirements[0]), release)
    } else {
        let requirements: Vec<Cow<'_, str>> = requirements
            .iter()
            .map(|requirement| version_text(requirement))
            .collect();
        let requirements: Vec<&str> = requirements
            .iter()
            .map(|requirement| requirement.as_ref())
            .collect();
        select_package_version_for(&versions, &requirements, packages.preference, release)
    }?;
    let (version, loader) = candidates[selected];
    Some((version.as_bytes().to_vec(), loader.clone()))
}

/// If `name` is provided and satisfies the requirements, `Some(Ok(version))`; if
/// provided but unsatisfactory, `Some(Err(code))`; if not provided, `None`.
fn check_provided(
    interp: &mut Interp,
    name: &[u8],
    exact: bool,
    requirements: &[Vec<u8>],
) -> Option<Result<Vec<u8>, Code>> {
    let version = interp.packages.borrow().provided.get(name)?.clone();
    Some(satisfy_provided(interp, name, version, exact, requirements))
}

fn satisfy_provided(
    interp: &mut Interp,
    name: &[u8],
    version: Vec<u8>,
    exact: bool,
    requirements: &[Vec<u8>],
) -> Result<Vec<u8>, Code> {
    let release = interp.runtime_version();
    let satisfied = requirements.is_empty()
        || if exact {
            version_matches_exact_for(
                &version_text(&version),
                &version_text(&requirements[0]),
                release,
            )
        } else {
            requirements.iter().any(|requirement| {
                version_satisfies_for(&version_text(&version), &version_text(requirement), release)
            })
        };
    if satisfied {
        Ok(version)
    } else {
        let mut message = b"version conflict for package \"".to_vec();
        message.extend_from_slice(name);
        message.extend_from_slice(b"\": have ");
        message.extend_from_slice(&version);
        message.extend_from_slice(b", need");
        append_requirements(&mut message, exact, requirements, release);
        Err(package_error(
            interp,
            &message,
            PackageDiagnostic::VersionConflict,
        ))
    }
}

/// `package ifneeded name version ?script?`.
fn ifneeded(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 4 || argv.len() > 5 {
        return interp.wrong_args(b"package ifneeded package version ?script?");
    }
    let (name, version) = (obj_bytes(argv[2]), obj_bytes(argv[3]));
    let release = interp.runtime_version();
    if !valid_version(&version, release) {
        return invalid_version(interp, &version);
    }
    let version = version_text(&version);
    if argv.len() == 5 {
        let index = interp
            .current_script()
            .map(obj_bytes)
            .filter(|path| !path.is_empty());
        let loader = Loader {
            script: obj_bytes(argv[4]),
            index,
        };
        interp
            .packages
            .borrow_mut()
            .ifneeded
            .entry(name)
            .or_default()
            .register(&version, loader, release);
        interp.set_result_bytes(b"");
    } else {
        let script = interp
            .packages
            .borrow()
            .ifneeded
            .get(&name)
            .and_then(|loaders| loaders.get(&version, release))
            .map(|loader| loader.script.clone())
            .unwrap_or_default();
        interp.set_result_bytes(&script);
    }
    Code::Ok
}

/// `package forget ?package ...?`.
fn forget(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    {
        let mut packages = interp.packages.borrow_mut();
        for &name in &argv[2..] {
            packages.forget(&obj_bytes(name));
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `package files package` — the files recorded while its loaders ran.
fn files(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 3 {
        return interp.wrong_args(b"package files package");
    }
    let objs: Vec<*mut TclObj> = interp
        .packages
        .borrow()
        .files
        .get(&obj_bytes(argv[2]))
        .into_iter()
        .flatten()
        .map(|path| crate::interp::new_string(path))
        .collect();
    interp.set_result(crate::list::new_list_obj(&objs));
    Code::Ok
}

/// `package unknown ?command?`.
fn unknown(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    match argv.len() {
        2 => {
            let u = interp.packages.borrow().unknown.clone();
            interp.set_result_bytes(&u);
            Code::Ok
        }
        3 => {
            interp.packages.borrow_mut().unknown = obj_bytes(argv[2]);
            interp.set_result_bytes(b"");
            Code::Ok
        }
        _ => interp.wrong_args(b"package unknown ?command?"),
    }
}

/// `package names` — sorted names of all provided / ifneeded packages.
fn names(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"package names");
    }
    let mut set: std::collections::BTreeSet<Vec<u8>> =
        interp.packages.borrow().provided.keys().cloned().collect();
    set.extend(interp.packages.borrow().ifneeded.keys().cloned());
    let objs: Vec<*mut TclObj> = set.iter().map(|n| crate::interp::new_string(n)).collect();
    interp.set_result(crate::list::new_list_obj(&objs));
    Code::Ok
}

/// `package versions name` — versions with an `ifneeded` script.
fn versions(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 3 {
        return interp.wrong_args(b"package versions package");
    }
    let name = obj_bytes(argv[2]);
    let vers: Vec<*mut TclObj> = interp
        .packages
        .borrow()
        .ifneeded
        .get(&name)
        .into_iter()
        .flat_map(PackageLoaders::iter)
        .map(|(version, _)| crate::interp::new_string(version.as_bytes()))
        .collect();
    interp.set_result(crate::list::new_list_obj(&vers));
    Code::Ok
}

fn vsatisfies_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let release = interp.runtime_version();
    if argv.len() < 4 || (argv.len() > 4 && !release.has_package_requirement_ranges()) {
        return interp.wrong_args(b"package vsatisfies version ?requirement ...?");
    }
    let version = obj_bytes(argv[2]);
    if !valid_version(&version, release) {
        return invalid_version(interp, &version);
    }
    for &requirement in &argv[3..] {
        let requirement = obj_bytes(requirement);
        if let Some(error) = invalid_requirement_kind(&requirement, release) {
            return invalid_requirement(interp, error);
        }
    }
    let satisfied = argv[3..].iter().any(|&requirement| {
        version_satisfies_for(
            &version_text(&version),
            &version_text(&obj_bytes(requirement)),
            release,
        )
    });
    interp.set_result_bytes(if satisfied { b"1" } else { b"0" });
    Code::Ok
}

fn vcompare_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 4 {
        return interp.wrong_args(b"package vcompare version1 version2");
    }
    let left = obj_bytes(argv[2]);
    let right = obj_bytes(argv[3]);
    let release = interp.runtime_version();
    if !valid_version(&left, release) {
        return invalid_version(interp, &left);
    }
    if !valid_version(&right, release) {
        return invalid_version(interp, &right);
    }
    let comparison = compare_versions(&left, &right, release);
    interp.set_result_bytes(match comparison {
        core::cmp::Ordering::Less => b"-1",
        core::cmp::Ordering::Equal => b"0",
        core::cmp::Ordering::Greater => b"1",
    });
    Code::Ok
}

fn version_text(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

fn valid_version(bytes: &[u8], release: TclVersion) -> bool {
    validate_version_for(&version_text(bytes), release)
}

enum InvalidRequirement {
    Version(Vec<u8>),
    Range(Vec<u8>),
}

fn invalid_requirement_kind(bytes: &[u8], release: TclVersion) -> Option<InvalidRequirement> {
    match validate_requirement_for(&version_text(bytes), release) {
        Ok(()) => None,
        Err(tcl_dialect::RequirementValidationError::InvalidVersion(version)) => {
            Some(InvalidRequirement::Version(version.as_bytes().to_vec()))
        }
        Err(tcl_dialect::RequirementValidationError::InvalidRange(requirement)) => {
            Some(InvalidRequirement::Range(requirement.as_bytes().to_vec()))
        }
    }
}

fn compare_versions(left: &[u8], right: &[u8], release: TclVersion) -> core::cmp::Ordering {
    compare_versions_for(&version_text(left), &version_text(right), release)
}

fn invalid_version(interp: &mut Interp, version: &[u8]) -> Code {
    let mut message = b"expected version number but got \"".to_vec();
    message.extend_from_slice(version);
    message.push(b'"');
    package_error(interp, &message, PackageDiagnostic::InvalidVersion)
}

fn invalid_requirement(interp: &mut Interp, error: InvalidRequirement) -> Code {
    match error {
        InvalidRequirement::Version(version) => invalid_version(interp, &version),
        InvalidRequirement::Range(requirement) => {
            let mut message = b"expected versionMin-versionMax but got \"".to_vec();
            message.extend_from_slice(&requirement);
            message.push(b'"');
            package_error(interp, &message, PackageDiagnostic::InvalidVersionRange)
        }
    }
}

#[cfg(test)]
mod tests {
    use tcl_dialect::TclVersion;

    use crate::counters;
    use crate::interp::{Code, Interp};

    fn leak_free(body: impl FnOnce(&mut Interp)) {
        counters::reset();
        {
            let mut interp = Interp::new();
            body(&mut interp);
        }
        assert_eq!(counters::finalize(), 0, "leak");
        assert_eq!(counters::double_free_count(), 0);
    }

    fn run(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?}",
            String::from_utf8_lossy(src)
        );
        i.result_bytes()
    }

    /// `package`'s subcommand word is a `Tcl_GetIndexFromObj(…,
    /// "option", 0)` table (`pkgOptions[]`, `tclPkg.c`), not an ensemble, so
    /// the miss sentence is `bad option`/`ambiguous option`, never an
    /// ensemble's `unknown or ambiguous subcommand` wording, and words
    /// abbreviate by unique prefix over the release's table.
    ///
    /// tclsh 9.0.5:
    ///   package x  -> bad option "x": must be …    [TCL LOOKUP INDEX option x]
    ///   package {} -> ambiguous option "": must be …
    ///   package v  -> ambiguous option "v": must be …  (vcompare/versions/vsatisfies)
    ///   package n  -> the names list
    #[test]
    fn package_option_word_resolves_like_tcl_get_index_from_obj() {
        const MUST: &str = "must be files, forget, ifneeded, names, prefer, present, provide, \
                            require, unknown, vcompare, versions, or vsatisfies";
        leak_free(|i| {
            let err = |i: &mut Interp, script: &[u8]| {
                assert_eq!(i.eval_str(script), Code::Error, "expected an error");
                String::from_utf8_lossy(&i.result_bytes()).into_owned()
            };
            assert_eq!(err(i, b"package x"), format!("bad option \"x\": {MUST}"));
            assert_eq!(
                err(i, b"package {}"),
                format!("ambiguous option \"\": {MUST}")
            );
            assert_eq!(
                err(i, b"package v"),
                format!("ambiguous option \"v\": {MUST}")
            );
            // A unique prefix resolves.
            assert_eq!(run(i, b"package provide foo 1.0"), b"");
            assert_eq!(
                run(i, b"llength [lsearch -all -exact [package n] foo]"),
                b"1"
            );
            // C's lookup error code travels with the message.
            assert_eq!(
                run(i, b"catch {package x} e opts; dict get $opts -errorcode"),
                b"TCL LOOKUP INDEX option x"
            );
        });
    }

    /// Each expected file is the fixture's output from the pinned tclsh for
    /// that release: removal of provided and loader records, same-prefix
    /// names, re-registration, loaders that forget themselves, and the
    /// release's option table (`f` is ambiguous with `files` from 9.0).
    #[test]
    fn package_forget_matches_pinned_tcl_releases() {
        const SCRIPT: &[u8] = include_bytes!("../tests/fixtures/c101_package_forget.tcl");
        const EXPECTED: [(TclVersion, &[u8]); 5] = [
            (
                TclVersion::V8_4,
                include_bytes!("../tests/fixtures/c101_package_forget/8.4.expected"),
            ),
            (
                TclVersion::V8_5,
                include_bytes!("../tests/fixtures/c101_package_forget/8.5.expected"),
            ),
            (
                TclVersion::V8_6,
                include_bytes!("../tests/fixtures/c101_package_forget/8.6.expected"),
            ),
            (
                TclVersion::V9_0,
                include_bytes!("../tests/fixtures/c101_package_forget/9.0.expected"),
            ),
            (
                TclVersion::V9_1,
                include_bytes!("../tests/fixtures/c101_package_forget/9.1.expected"),
            ),
        ];
        for (release, expected) in EXPECTED {
            leak_free(|i| {
                i.set_runtime_version(release);
                let code = i.eval_str(SCRIPT);
                assert_eq!(
                    (
                        code,
                        String::from_utf8_lossy(&i.result_bytes()).into_owned()
                    ),
                    (
                        Code::Ok,
                        String::from_utf8_lossy(expected.strip_suffix(b"\n").unwrap_or(expected))
                            .into_owned()
                    ),
                    "{release:?}"
                );
            });
        }
    }

    /// `package files` reports the registering script and each file a selected
    /// loader sources, as each pinned tclsh does for the fixture: nested
    /// loaders, errors and retries, a missing file, `-nopkg`, a decoding
    /// failure, a loader that forgets itself, and forget. Releases before 9.0
    /// have no `files`.
    #[test]
    fn package_files_matches_pinned_tcl_releases() {
        const DIR: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/c102_package_files"
        );
        const EXPECTED: [(TclVersion, &[u8]); 5] = [
            (
                TclVersion::V8_4,
                include_bytes!("../tests/fixtures/c102_package_files/expected/8.4.expected"),
            ),
            (
                TclVersion::V8_5,
                include_bytes!("../tests/fixtures/c102_package_files/expected/8.5.expected"),
            ),
            (
                TclVersion::V8_6,
                include_bytes!("../tests/fixtures/c102_package_files/expected/8.6.expected"),
            ),
            (
                TclVersion::V9_0,
                include_bytes!("../tests/fixtures/c102_package_files/expected/9.0.expected"),
            ),
            (
                TclVersion::V9_1,
                include_bytes!("../tests/fixtures/c102_package_files/expected/9.1.expected"),
            ),
        ];
        let script = format!("set ::base {{{DIR}}}\nsource [file join $::base cases.tcl]");
        for (release, expected) in EXPECTED {
            leak_free(|i| {
                i.set_runtime_version(release);
                let code = i.eval_str(script.as_bytes());
                assert_eq!(
                    (
                        code,
                        String::from_utf8_lossy(&i.result_bytes()).into_owned()
                    ),
                    (
                        Code::Ok,
                        String::from_utf8_lossy(expected.strip_suffix(b"\n").unwrap_or(expected))
                            .into_owned()
                    ),
                    "{release:?}"
                );
            });
        }
    }

    #[test]
    fn core_require_and_provide() {
        leak_free(|i| {
            assert_eq!(run(i, b"package require -exact tcl 9.0.5"), b"9.0.5");
            assert_eq!(run(i, b"package require Tcl 8.5-"), b"9.0.5");
            assert_eq!(run(i, b"package provide Tcl"), b"9.0.5");
            run(i, b"package provide mypkg 1.2");
            assert_eq!(run(i, b"package require mypkg"), b"1.2");
            assert_eq!(i.eval_str(b"package require nosuch"), Code::Error);
        });
    }

    #[test]
    fn vsatisfies_and_vcompare() {
        leak_free(|i| {
            assert_eq!(run(i, b"package vsatisfies 9.0.4 9.0-"), b"1");
            assert_eq!(run(i, b"package vsatisfies 9.0.4 8.5-9.0"), b"0");
            assert_eq!(run(i, b"package vsatisfies 8.6.1 8.5"), b"1");
            assert_eq!(run(i, b"package vsatisfies 9.0 8.5"), b"0");
            assert_eq!(run(i, b"package vcompare 8.5 9.0"), b"-1");
            assert_eq!(run(i, b"package vcompare 9.0.4 9.0.4"), b"0");
        });
    }

    #[test]
    fn loader_identity_is_rebuilt_when_the_release_pin_changes() {
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            run(i, b"package ifneeded q 1.2+platform original; package ifneeded q 1.2.0+other replacement");
            assert_eq!(run(i, b"package ifneeded q 1.2"), b"replacement");
            assert_eq!(run(i, b"package versions q"), b"1.2+platform");

            i.set_runtime_version(TclVersion::V8_6);
            assert_eq!(run(i, b"package ifneeded q 1.2"), b"");
            assert_eq!(run(i, b"package versions q"), b"");
            run(i, b"package ifneeded q 1.2 compatible");
            assert_eq!(run(i, b"package ifneeded q 1.2.0"), b"compatible");
            assert_eq!(run(i, b"package versions q"), b"1.2");

            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(run(i, b"package ifneeded q 1.2+new"), b"compatible");
            assert_eq!(run(i, b"package versions q"), b"1.2+platform");
        });
    }

    #[test]
    fn package_versions_use_the_pinned_shared_release_policy() {
        leak_free(|i| {
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            for command in [
                "package provide p 1.2+x",
                "package ifneeded p 1.2+x {}",
                "package vsatisfies 1.2 1.2+x",
                "package vcompare 1.2+x 1.2",
                "package require absent 1.2+x",
                "package present absent 1.2+x",
            ] {
                assert_eq!(i.eval_str(command.as_bytes()), Code::Error, "{command}");
                let caught =
                    format!("catch {{{command}}} message options; dict get $options -errorcode");
                assert_eq!(run(i, caught.as_bytes()), b"TCL VALUE VERSION", "{command}");
            }
            assert_eq!(run(i, b"package provide p 1.2"), b"");
            assert_eq!(
                run(i, b"catch {package provide p 1.3} message; set message"),
                b"conflicting versions provided for package \"p\": 1.2, then 1.3"
            );
            assert_eq!(
                run(
                    i,
                    b"catch {package provide p 1.3} message options; dict get $options -errorcode"
                ),
                b"TCL PACKAGE VERSIONCONFLICT"
            );

            i.set_runtime_version(tcl_dialect::TclVersion::V9_0);
            assert_eq!(
                run(
                    i,
                    b"catch {package vsatisfies 1 1-bad} message; set message"
                ),
                b"expected version number but got \"bad\""
            );
            assert_eq!(
                run(i, b"catch {package vsatisfies 1 1-2-3} message options; dict get $options -errorcode"),
                b"TCL VALUE VERSIONRANGE"
            );
            assert_eq!(run(i, b"package provide q 1.2+x"), b"");
            assert_eq!(run(i, b"package provide q 1.2+y"), b"");
            assert_eq!(run(i, b"package vcompare 1.2+x 1.2"), b"0");
            assert_eq!(
                run(i, b"package ifneeded r 1.2+x {package provide r 1.2+x}"),
                b""
            );
            assert_eq!(run(i, b"package require -exact r 1.2+y"), b"1.2+x");
            run(
                i,
                b"proc package_callback args {set ::package_callback $args}",
            );
            run(i, b"package unknown package_callback");
            assert_eq!(
                run(
                    i,
                    b"catch {package require -exact absent {1.2+x space{brace}}}; set ::package_callback"
                ),
                b"absent {1.2+x space{brace}-1.2+x space{brace}}"
            );
        });
    }

    /// Structured package codes arrive at 8.6 and `package present`'s lookup
    /// code at 8.5; 8.4 spells an exact requirement bare. Measured on tclsh
    /// 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 (#2229).
    #[test]
    fn package_error_codes_follow_the_pinned_release() {
        let probe = |i: &mut Interp, script: &str| {
            let caught =
                format!("set ::errorCode SENTINEL; list [catch {{{script}}} m] $m $::errorCode");
            String::from_utf8(run(i, caught.as_bytes())).expect("utf-8")
        };
        for version in TclVersion::ALL {
            leak_free(|i| {
                i.set_runtime_version(version);
                let structured = version >= TclVersion::V8_6;
                let pick = |code: &'static str| if structured { code } else { "NONE" };
                run(i, b"package provide foo 1");
                let need = if version == TclVersion::V8_4 {
                    "1.1"
                } else {
                    "exactly 1.1"
                };
                assert_eq!(
                    probe(i, "package require -exact foo 1.1"),
                    format!(
                        "1 {{version conflict for package \"foo\": have 1, need {need}}} {}",
                        tcl_syntax::list::list_element(pick("TCL PACKAGE VERSIONCONFLICT"))
                    ),
                    "{version:?}"
                );
                assert_eq!(
                    probe(i, "package require nope 1.2"),
                    format!(
                        "1 {{can't find package nope 1.2}} {}",
                        tcl_syntax::list::list_element(pick("TCL PACKAGE UNFOUND"))
                    ),
                    "{version:?}"
                );
                assert_eq!(
                    probe(i, "package vcompare a 1"),
                    format!(
                        "1 {{expected version number but got \"a\"}} {}",
                        tcl_syntax::list::list_element(pick("TCL VALUE VERSION"))
                    ),
                    "{version:?}"
                );
                let lookup = if version >= TclVersion::V8_5 {
                    "{TCL LOOKUP PACKAGE nope}"
                } else {
                    "NONE"
                };
                assert_eq!(
                    probe(i, "package present nope"),
                    format!("1 {{package nope is not present}} {lookup}"),
                    "{version:?}"
                );
            });
        }
    }

    #[test]
    fn tcl84_package_require_rejects_malformed_arity_before_callback() {
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            run(
                i,
                b"proc remember args {set ::seen $args; error stop}; package unknown remember",
            );
            let expected = tcl_syntax::list::join_list([
                "1",
                r#"wrong # args: should be "package require ?-exact? package ?version?""#,
                "untouched",
                "NONE",
            ]);
            for call in [
                "package require",
                "package require -exact",
                "package require -exact p",
                "package require -exact p 2.0 3.0",
                "package require p 2.0 3.0",
            ] {
                let input = format!(
                    "set seen untouched; list [catch {{{call}}} msg] $msg $seen $::errorCode"
                );
                assert_eq!(run(i, input.as_bytes()), expected.as_bytes(), "{call}");
            }
        });
    }

    #[test]
    fn package_unknown_receives_the_release_specific_requirements() {
        for version in TclVersion::ALL {
            leak_free(|i| {
                i.set_runtime_version(version);
                run(
                    i,
                    b"proc pkgUnknown args {set ::seen $args; error captured}",
                );
                run(i, b"package unknown pkgUnknown");
                let legacy = version == TclVersion::V8_4;
                for (command, expected) in [
                    (
                        "package require {a b}",
                        if legacy { "{a b} {}" } else { "{a b} 0-" },
                    ),
                    ("package require explicit 2.0", "explicit 2.0"),
                    (
                        "package require -exact precise 2.0",
                        if legacy {
                            "precise 2.0 -exact"
                        } else {
                            "precise 2.0-2.0"
                        },
                    ),
                ] {
                    let script = format!("set seen skipped; catch {{{command}}}; set seen");
                    assert_eq!(
                        run(i, script.as_bytes()),
                        expected.as_bytes(),
                        "{version:?}: {command}"
                    );
                }
                let multiple = b"set seen skipped; set rc [catch {package require multi 2.0 3.0} msg]; list $rc $seen";
                let expected = if legacy {
                    "1 skipped"
                } else {
                    "1 {multi 2.0 3.0}"
                };
                assert_eq!(run(i, multiple), expected.as_bytes(), "{version:?}");
            });
        }
    }

    fn mismatch_result(selected: &str, provided: &str, marker: &str, error_code: &str) -> String {
        format!(
            "1 {{attempt to provide package witness {selected} failed: package witness {provided} provided instead}} {{}} {marker} {error_code}"
        )
    }

    #[test]
    fn package_require_validates_selected_loader_version_per_release() {
        const ORDINARY: &[u8] = b"package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";
        const REQUIREMENT_COMPATIBLE: &[u8] = b"package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 2.1 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require witness 2.0} result]; list $rc $result [package provide witness] $marker $errorCode";
        const REQUIREMENT_INCOMPATIBLE: &[u8] = b"package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.1 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require witness 3.0} result]; list $rc $result [package provide witness] $marker $errorCode";
        const EXACT_SELECTED: &[u8] = b"package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require -exact witness 3.0} result]; list $rc $result [package provide witness] $marker $errorCode";
        const EXACT_MATCH: &[u8] = b"package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 3.0}; set rc [catch {package require -exact witness 3.0} result]; list $rc $result [package provide witness] $marker $errorCode";
        const EXACT_UNSELECTED: &[u8] = b"package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 3.0}; set rc [catch {package require -exact witness 2.0} result]; list $rc $result [package provide witness] $marker $errorCode";
        const NO_PROVIDE: &[u8] = b"package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes}; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";

        for release in TclVersion::ALL {
            let modern = !matches!(release, TclVersion::V8_4 | TclVersion::V8_5);
            let mismatch_code = if modern {
                "{TCL PACKAGE WRONGPROVIDE}"
            } else {
                "NONE"
            };
            let unfound_code = if modern {
                "{TCL PACKAGE UNFOUND}"
            } else {
                "NONE"
            };
            let unprovided_code = if modern {
                "{TCL PACKAGE UNPROVIDED}"
            } else {
                "NONE"
            };

            let check = |script: &[u8], expected: &str, label: &str| {
                leak_free(|interp| {
                    interp.set_runtime_version(release);
                    assert_eq!(
                        run(interp, script),
                        expected.as_bytes(),
                        "{label} {release:?}"
                    );
                });
            };
            if release == TclVersion::V8_4 {
                check(ORDINARY, "0 2.0 2.0 yes NONE", "ordinary");
                check(REQUIREMENT_COMPATIBLE, "0 2.0 2.0 yes NONE", "compatible");
            } else {
                check(
                    ORDINARY,
                    &mismatch_result("3.0", "2.0", "yes", mismatch_code),
                    "ordinary",
                );
                check(
                    REQUIREMENT_COMPATIBLE,
                    &mismatch_result("2.1", "2.0", "yes", mismatch_code),
                    "compatible",
                );
            }
            check(
                REQUIREMENT_INCOMPATIBLE,
                &mismatch_result("3.1", "2.0", "yes", mismatch_code),
                "incompatible",
            );
            check(
                EXACT_SELECTED,
                &mismatch_result("3.0", "2.0", "yes", mismatch_code),
                "selected exact",
            );
            check(EXACT_MATCH, "0 3.0 3.0 yes NONE", "exact success");
            let exact_unfound = if release == TclVersion::V8_4 {
                format!("1 {{can't find package witness 2.0}} {{}} no {unfound_code}")
            } else {
                format!("1 {{can't find package witness exactly 2.0}} {{}} no {unfound_code}")
            };
            check(EXACT_UNSELECTED, &exact_unfound, "unselected exact");
            let no_provide = format!("1 {{attempt to provide package witness 3.0 failed: no version of package witness provided}} {{}} yes {unprovided_code}");
            check(NO_PROVIDE, &no_provide, "no provide");
        }
    }

    #[test]
    fn package_require_validates_callback_registered_loader_without_direct_provide() {
        const WRONG: &[u8] = b"proc discover {name args} {package ifneeded $name 3.0 {set ::marker yes; package provide witness 2.0}}; package unknown discover; set marker no; set errorCode NONE; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";
        const MATCH: &[u8] = b"proc discover {name args} {package ifneeded $name 3.0 {set ::marker yes; package provide witness 3.0}}; package unknown discover; set marker no; set errorCode NONE; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";
        const NO_PROVIDE: &[u8] = b"proc discover {name args} {package ifneeded $name 3.0 {set ::marker yes}}; package unknown discover; set marker no; set errorCode NONE; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";

        for release in TclVersion::ALL {
            let wrong = if release == TclVersion::V8_4 {
                "0 2.0 2.0 yes NONE"
            } else if matches!(release, TclVersion::V8_5) {
                "1 {attempt to provide package witness 3.0 failed: package witness 2.0 provided instead} {} yes NONE"
            } else {
                "1 {attempt to provide package witness 3.0 failed: package witness 2.0 provided instead} {} yes {TCL PACKAGE WRONGPROVIDE}"
            };
            let no_provide = if matches!(release, TclVersion::V8_4 | TclVersion::V8_5) {
                "1 {attempt to provide package witness 3.0 failed: no version of package witness provided} {} yes NONE"
            } else {
                "1 {attempt to provide package witness 3.0 failed: no version of package witness provided} {} yes {TCL PACKAGE UNPROVIDED}"
            };
            for (label, script, expected) in [
                ("wrong", WRONG, wrong),
                ("match", MATCH, "0 3.0 3.0 yes NONE"),
                ("no provide", NO_PROVIDE, no_provide),
            ] {
                leak_free(|i| {
                    i.set_runtime_version(release);
                    assert_eq!(run(i, script), expected.as_bytes(), "{release:?}: {label}");
                });
            }
        }
    }

    fn retry_row(message: &str, error_code: &str, unnamed: &str, named: &str) -> String {
        tcl_syntax::list::join_list([
            "1", message, "", "1", error_code, "1", unnamed, named, "1", message, "", "1",
            error_code, "1", unnamed, named, "2",
        ])
    }

    #[test]
    fn package_require_failure_keeps_loader_for_retry_and_records_frame() {
        const SCRIPT: &[u8] = include_bytes!("../tests/fixtures/c88_loader_retry.tcl");

        for release in TclVersion::ALL {
            let structured = release >= TclVersion::V8_6;
            let code = if structured {
                "TCL PACKAGE WRONGPROVIDE"
            } else {
                "NONE"
            };
            let unprovided = if structured {
                "TCL PACKAGE UNPROVIDED"
            } else {
                "NONE"
            };
            let (unnamed, named) = if release == TclVersion::V8_4 {
                ("1", "0")
            } else {
                ("0", "1")
            };
            let wrong = retry_row(
                "attempt to provide package witness 3.0 failed: package witness 2.0 provided instead",
                code,
                unnamed,
                named,
            );
            let absent = retry_row(
                "attempt to provide package absent 3.0 failed: no version of package absent provided",
                unprovided,
                unnamed,
                named,
            );
            let expected = tcl_syntax::list::join_list([wrong, absent]);
            leak_free(|i| {
                i.set_runtime_version(release);
                assert_eq!(run(i, SCRIPT), expected.as_bytes(), "{release:?}");
            });
        }
    }

    #[test]
    fn ifneeded_and_unknown() {
        leak_free(|i| {
            run(i, b"package ifneeded foo 1.0 {set loaded yes}");
            assert_eq!(run(i, b"package ifneeded foo 1.0"), b"set loaded yes");
            run(i, b"package unknown myhandler");
            assert_eq!(run(i, b"package unknown"), b"myhandler");
        });
    }
}
