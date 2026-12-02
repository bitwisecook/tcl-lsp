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

//! Channel-driver options and their value grammars, shared by `chan configure`
//! and `fconfigure`. A driver catalogue is not proof of a live channel's type.

use crate::hover::OptionSpec;
mod validation;
use tcl_dialect::{
    TclVersion,
    model::{Family, SpecSurface, SurfaceQuery},
};
pub use validation::{ChannelValueValidation, read_channel_list};

/// A channel driver family. Generic rows apply to every family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKind {
    /// Generic channel configuration shared by all drivers.
    Generic,
    /// Ordinary file channel.
    File,
    /// TCP client or server socket.
    Socket,
    /// Serial/terminal channel.
    Serial,
    /// Platform console channel.
    Console,
    /// User-defined reflected channel; custom options remain open.
    Reflected,
}

/// Whether a driver option may be queried or set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelOptionAccess {
    /// Query and assignment are supported.
    ReadWrite,
    /// Query only.
    Query,
    /// Assignment only.
    Set,
}

/// Grammar of an authored option value; platform-specific formats stay open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelValueGrammar {
    /// Strict Tcl boolean: boolean words or exactly zero or one.
    Boolean,
    /// Tcl wide integer, possibly clamped by the channel setter.
    Integer,
    /// Unique prefix of full, line or none.
    Buffering,
    /// Exact encoding profile name.
    Profile,
    /// Exact console/terminal input mode.
    InputMode,
    /// Platform-specific serial handshaking mode.
    Handshake,
    /// One translation word or an input/output pair of words.
    Translation,
    /// Release-selected EOF character or input/output character pair.
    EofChar,
    /// Name in the reference release's encoding catalogue.
    Encoding,
    /// Driver-specific data whose grammar is not yet described.
    DriverValue,
}

/// One authored channel option, including its driver and value contract.
#[derive(Debug, Clone)]
pub struct ChannelOption {
    /// Shared completion, availability and option-scanning descriptor.
    pub option: OptionSpec,
    /// Driver families supplying this option; Generic applies to every driver.
    pub kinds: &'static [ChannelKind],
    /// Query/set capabilities, separate from the setter's value grammar.
    pub access: ChannelOptionAccess,
    /// Grammar for a literal assigned value.
    pub grammar: ChannelValueGrammar,
}

const BUFFERING: &[&str] = &["full", "line", "none"];
const PROFILES: &[&str] = &["strict", "tcl8", "replace"];
const INPUT_MODES: &[&str] = &["normal", "password", "raw", "reset"];
const HANDSHAKES: &[&str] = &["none", "rtscts", "xonxoff", "dtrdsr"];
/// The channel option rows supplied by the installed Tcl surface.
#[must_use]
pub fn channel_options() -> &'static [ChannelOption] {
    crate::try_installed()
        .and_then(|set| set.surface("tcl"))
        .map_or(&[], |surface| surface.hooks.channel_options)
}

/// Driver-specific rows plus generic rows, respecting the selected release.
pub fn options_for(
    kind: ChannelKind,
    version: TclVersion,
) -> impl Iterator<Item = &'static ChannelOption> {
    let query = SurfaceQuery::core(Family::Tcl, version.version_string());
    channel_options().iter().filter(move |row| {
        (row.kinds.contains(&ChannelKind::Generic) || row.kinds.contains(&kind))
            && row
                .option
                .supports_dialect(Some(query), Some(SpecSurface::ALL_TCL))
    })
}
