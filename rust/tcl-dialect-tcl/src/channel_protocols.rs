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

//! Callback signatures authored by Tcl's channel command surface.

use tcl_dialect::TclVersion;
use tcl_registry::channel_protocols::{ChannelCallbackProtocol, ChannelMethod, MethodRequirement};
use tcl_registry::hover::{OptionArg, OptionValue};
use tcl_registry::{AppendedArity, AppendedAritySet};

pub(crate) static PROTOCOLS: &[(ChannelCallbackProtocol, &[ChannelMethod], AppendedArity)] = &[
    (
        ChannelCallbackProtocol::Reflected,
        REFLECTED,
        appended_arity(ChannelCallbackProtocol::Reflected),
    ),
    (
        ChannelCallbackProtocol::Transform,
        TRANSFORM,
        appended_arity(ChannelCallbackProtocol::Transform),
    ),
    (
        ChannelCallbackProtocol::SocketServer,
        SOCKET_SERVER,
        appended_arity(ChannelCallbackProtocol::SocketServer),
    ),
    (
        ChannelCallbackProtocol::Copy,
        COPY,
        appended_arity(ChannelCallbackProtocol::Copy),
    ),
];

const REFLECTED: &[ChannelMethod] = &[
    method(
        "initialize",
        &["initialize", "channel", "mode"],
        MethodRequirement::Always,
        &[],
    ),
    method(
        "finalize",
        &["finalize", "channel"],
        MethodRequirement::Always,
        &[],
    ),
    method(
        "watch",
        &["watch", "channel", "events"],
        MethodRequirement::Always,
        &[],
    ),
    method(
        "read",
        &["read", "channel", "count"],
        MethodRequirement::Readable,
        &[],
    ),
    method(
        "write",
        &["write", "channel", "data"],
        MethodRequirement::Writable,
        &[],
    ),
    method(
        "seek",
        &["seek", "channel", "offset", "base"],
        MethodRequirement::Optional,
        &[],
    ),
    method(
        "configure",
        &["configure", "channel", "option", "value"],
        MethodRequirement::Optional,
        &[],
    ),
    method(
        "cget",
        &["cget", "channel", "option"],
        MethodRequirement::Optional,
        &["cgetall"],
    ),
    method(
        "cgetall",
        &["cgetall", "channel"],
        MethodRequirement::Optional,
        &["cget"],
    ),
    method(
        "blocking",
        &["blocking", "channel", "mode"],
        MethodRequirement::Optional,
        &[],
    ),
    ChannelMethod {
        min_tcl: TclVersion::V9_0,
        ..method(
            "truncate",
            &["truncate", "channel", "length"],
            MethodRequirement::Optional,
            &[],
        )
    },
];
const TRANSFORM: &[ChannelMethod] = &[
    transform_method(
        "initialize",
        &["initialize", "handle", "mode"],
        MethodRequirement::Always,
        &[],
    ),
    transform_method(
        "finalize",
        &["finalize", "handle"],
        MethodRequirement::Always,
        &[],
    ),
    transform_method(
        "read",
        &["read", "handle", "data"],
        MethodRequirement::Optional,
        &[],
    ),
    transform_method(
        "write",
        &["write", "handle", "data"],
        MethodRequirement::Optional,
        &[],
    ),
    transform_method(
        "drain",
        &["drain", "handle"],
        MethodRequirement::Optional,
        &["read"],
    ),
    transform_method(
        "flush",
        &["flush", "handle"],
        MethodRequirement::Optional,
        &["write"],
    ),
    transform_method(
        "clear",
        &["clear", "handle"],
        MethodRequirement::Optional,
        &[],
    ),
    transform_method(
        "limit?",
        &["limit?", "handle"],
        MethodRequirement::Optional,
        &[],
    ),
];
const SOCKET_SERVER: &[ChannelMethod] = &[ChannelMethod {
    min_tcl: TclVersion::V8_4,
    ..method(
        "accepted",
        &["channel", "address", "port"],
        MethodRequirement::Always,
        &[],
    )
}];
const COPY: &[ChannelMethod] = &[
    ChannelMethod {
        min_tcl: TclVersion::V8_4,
        ..method("success", &["count"], MethodRequirement::Always, &[])
    },
    ChannelMethod {
        min_tcl: TclVersion::V8_4,
        ..method(
            "error",
            &["count", "message"],
            MethodRequirement::Always,
            &[],
        )
    },
];

const fn method(
    name: &'static str,
    appended_words: &'static [&'static str],
    requirement: MethodRequirement,
    requires: &'static [&'static str],
) -> ChannelMethod {
    ChannelMethod {
        name,
        appended_words,
        requirement,
        min_tcl: TclVersion::V8_5,
        requires,
    }
}

const fn transform_method(
    name: &'static str,
    appended_words: &'static [&'static str],
    requirement: MethodRequirement,
    requires: &'static [&'static str],
) -> ChannelMethod {
    ChannelMethod {
        min_tcl: TclVersion::V8_6,
        ..method(name, appended_words, requirement, requires)
    }
}

const fn required_counts(methods: &[ChannelMethod]) -> [u8; 2] {
    let mut min = u8::MAX;
    let mut max = 0;
    let mut index = 0;
    while index < methods.len() {
        if matches!(methods[index].requirement, MethodRequirement::Always) {
            let count = methods[index].appended_count();
            if count < min {
                min = count;
            }
            if count > max {
                max = count;
            }
        }
        index += 1;
    }
    [min, max]
}
const REFLECTED_COUNTS: [u8; 2] = required_counts(REFLECTED);
const TRANSFORM_COUNTS: [u8; 2] = required_counts(TRANSFORM);
const COPY_COUNTS: [u8; 2] = required_counts(COPY);

/// Counts every handler must accept. Optional methods are checked only
/// after their advertised presence is independently known.
#[must_use]
pub(crate) const fn appended_arity(protocol: ChannelCallbackProtocol) -> AppendedArity {
    match protocol {
        ChannelCallbackProtocol::Reflected => {
            AppendedArity::OneOf(AppendedAritySet::from_sorted_unique(&REFLECTED_COUNTS))
        }
        ChannelCallbackProtocol::Transform => {
            AppendedArity::OneOf(AppendedAritySet::from_sorted_unique(&TRANSFORM_COUNTS))
        }
        ChannelCallbackProtocol::SocketServer => {
            AppendedArity::Exactly(SOCKET_SERVER[0].appended_count())
        }
        ChannelCallbackProtocol::Copy => {
            AppendedArity::OneOf(AppendedAritySet::from_sorted_unique(&COPY_COUNTS))
        }
    }
}

/// Deferred callback option whose arity is derived from this protocol.
#[must_use]
pub(crate) const fn option(protocol: ChannelCallbackProtocol, hint: &'static str) -> OptionValue {
    OptionValue::Takes(OptionArg {
        role: tcl_registry::ArgRole::CommandPrefix,
        script_timing: tcl_registry::ScriptTiming::Deferred,
        hint,
        callback_protocol: Some(protocol),
        appended_arity: appended_arity(protocol),
        ..OptionArg::DEFAULT
    })
}
#[cfg(test)]
mod tests;
