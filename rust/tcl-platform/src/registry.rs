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

//! The Windows registry, as `tcl::registry` uses it.

/// The Windows error a registry call failed with, and Windows' text for it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegistryError {
    pub code: u32,
    pub message: String,
}

/// Which step of an operation on a key failed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RegistryFailure {
    /// The key could not be opened or made.
    Open(RegistryError),
    /// The key is open, and what was asked of it failed.
    Operation(RegistryError),
}

/// A predefined key, below which every other one is.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RegistryRoot {
    LocalMachine,
    Users,
    ClassesRoot,
    CurrentUser,
    CurrentConfig,
    PerformanceData,
    DynData,
}

/// Whose view of the registry a program gets on a 64-bit Windows.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum RegistryView {
    /// That of the running program.
    #[default]
    Own,
    Bits32,
    Bits64,
}

/// The name of a key.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct RegistryKey<'a> {
    /// The other computer whose registry is meant, as `\\name`.
    pub computer: Option<&'a str>,
    pub root: RegistryRoot,
    /// The names below the root, with `\` between them.
    pub path: &'a str,
    pub view: RegistryView,
}

/// The registry of a Windows host.
pub trait Registry {
    /// The names of the keys directly below `key`.
    ///
    /// # Errors
    /// Windows' error.
    fn keys(&self, key: RegistryKey<'_>) -> Result<Vec<String>, RegistryFailure>;

    /// The names of the values of `key`.
    ///
    /// # Errors
    /// Windows' error.
    fn values(&self, key: RegistryKey<'_>) -> Result<Vec<String>, RegistryFailure>;

    /// The type and data of the value `name` of `key`.
    ///
    /// # Errors
    /// Windows' error.
    fn value(&self, key: RegistryKey<'_>, name: &str) -> Result<(u32, Vec<u8>), RegistryFailure>;

    /// Makes `key`, and those above it that are missing.
    ///
    /// # Errors
    /// Windows' error.
    fn create(&self, key: RegistryKey<'_>) -> Result<(), RegistryFailure>;

    /// Makes `key` if it is missing and stores `data` as its value `name`.
    ///
    /// # Errors
    /// Windows' error.
    fn set_value(
        &self,
        key: RegistryKey<'_>,
        name: &str,
        kind: u32,
        data: &[u8],
    ) -> Result<(), RegistryFailure>;

    /// Removes the value `name` of `key`.
    ///
    /// # Errors
    /// Windows' error.
    fn delete_value(&self, key: RegistryKey<'_>, name: &str) -> Result<(), RegistryFailure>;

    /// Removes the key `name` of `parent` with everything below it.
    ///
    /// # Errors
    /// Windows' error.
    fn delete_key(&self, parent: RegistryKey<'_>, name: &str) -> Result<(), RegistryFailure>;

    /// Tells every window that the settings called `name` changed, and waits up
    /// to `milliseconds` for each: what `SendMessageTimeout` returns and stores.
    fn broadcast(&self, name: &str, milliseconds: u32) -> (i64, i64);
}
