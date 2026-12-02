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

//! Interpreter constructors for tests and harnesses, enabled by the
//! `test-support` feature.
//!
//! Every interpreter names its commands through the native core of an explicit
//! release ([`Vm::with_native_core`]). An interpreter without one refuses every
//! command name, so there is no public constructor that builds one. These
//! helpers keep a harness to one line: a native-core VM of the named release,
//! over the platform's standard host ([`crate::standard_host`]), with the
//! core's bootstrap variables only and no package path.
//!
//! Embedders that ship construct with [`Vm::with_native_core`] themselves and
//! name their own host and bootstrap inputs.

use std::io::Write;

use crate::Vm;

/// The engine a harness runs when it names no release: Tcl 9.0's native core.
pub const DEFAULT_ENVIRONMENT: &str = "tcl9.0";

/// The pinned profile of `environment` (a dialect name such as `"tcl8.6"`),
/// resolved through the one environment ingress.
#[must_use]
pub fn profile(environment: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::resolve_environment(environment).unit_profile()
}

/// [`native_vm_with_output`] writing `puts` output to stdout.
#[must_use]
pub fn native_vm() -> Vm {
    native_vm_with_output(Box::new(std::io::stdout()))
}

/// The harness default: the Tcl 9.0 native core names commands, and the VM
/// is pinned to the permissive fallback profile
/// ([`tcl_dialect::DialectProfile::plain_tcl`]) that a profile-less module —
/// one lowered against `CommandRegistry::build_default()`, or compiled by
/// `BytecodeCompileService::default()` — is compiled for. Native admission
/// still requires its preflight capabilities. A harness that compiles for a
/// named release builds with
/// [`native_vm_for_release`] or [`native_vm_for_profile`] instead.
#[must_use]
pub fn native_vm_with_output(out: Box<dyn Write>) -> Vm {
    let mut vm = native_vm_for_profile(profile(DEFAULT_ENVIRONMENT), out);
    vm.set_dialect_profile(tcl_dialect::DialectProfile::plain_tcl());
    vm
}

/// A native-core VM of `release` (the plain-Tcl profile of that release, as
/// [`Vm::set_runtime_version`] pins it) writing `puts` output to `out`.
#[must_use]
pub fn native_vm_for_release(release: tcl_dialect::TclVersion, out: Box<dyn Write>) -> Vm {
    native_vm_for_profile(profile(release.dialect_profile_name()), out)
}

/// A native-core VM of `environment` (a dialect name such as `"tcl8.6"`)
/// writing `puts` output to `out`.
#[must_use]
pub fn native_vm_for(environment: &str, out: Box<dyn Write>) -> Vm {
    native_vm_for_profile(profile(environment), out)
}

/// A native-core VM of `profile` writing `puts` output to `out`.
///
/// # Panics
///
/// When `profile` names no native engine (it has no measured execution point,
/// so no interpreter of it can name a command).
#[must_use]
pub fn native_vm_for_profile(
    profile: &'static tcl_dialect::DialectProfile,
    out: Box<dyn Write>,
) -> Vm {
    native_vm_for_profile_on_host(profile, out, crate::standard_host())
}

/// [`native_vm_for_profile`] over an explicitly supplied host, such as one
/// carrying a loaded native integer formatter.
pub fn native_vm_for_profile_on_host(
    profile: &'static tcl_dialect::DialectProfile,
    out: Box<dyn Write>,
    host: std::rc::Rc<dyn tcl_platform::Host>,
) -> Vm {
    let mut vm = Vm::with_native_core(
        out,
        host,
        profile,
        tcl_registry::special_vars::NativeBootstrapInputs::default(),
    )
    .unwrap_or_else(|| {
        panic!(
            "profile {} has no native core to build an interpreter over",
            profile.name
        )
    });
    // jimsh loads its static extensions before it reads a script; the C
    // releases have no scripted library in this roster.
    for &library in tcl_native_model::native_scripted_distribution::NativeScriptedLibrary::ALL {
        vm.install_scripted_library(library);
    }
    if vm
        .actual_native_invocation_dialect()
        .binary_scripted_ingress()
        .is_some()
    {
        crate::cmd_binary::register(&mut vm);
    }
    vm
}
