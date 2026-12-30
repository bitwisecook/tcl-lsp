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

//! `fconfigure` — set and get options on a channel.
//!
//! Present in every Tcl version from 8.4 through 9.1 (unlike the `chan`
//! ensemble, which is 8.5+ — see `chan_.rs`). Tcl 9.0/9.1's own
//! `fconfigure.n` page has been reduced to a two-line stub — "The
//! `fconfigure` command has been superceded by the `chan configure`
//! command which supports the same syntax and options" — so the 9.0/9.1
//! facts captured below come from `chan.n`'s `configure` subcommand
//! section (confirmed identical option surface) rather than from
//! `fconfigure.n` itself for those two versions.
//!
//! The `ALL_TCL` surface on the command spec below is deliberate, not an
//! oversight: iRules bans `fconfigure`, and `ALL_TCL` does not carry an iRules
//! row, so this spec is simply absent under iRules — the same pattern
//! `chan_.rs` documents for `chan`.

use crate::channel_options::CONFIGURE_OPTIONS;
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "fconfigure channelId ?optionName? ?value ...?",
    ..FormSpec::DEFAULT
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "fconfigure",
        // tclsh 8.5 to 9.1: a reflected channel handler that breaks raises an error.
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::NORMAL_OR_ERROR,
        ),
        // Native compileProc registration: pinned C Tcl 8.4.20–9.1.0 tclBasic.c.
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("fconfigure"),
        surface: Some(SpecSurface::ALL_TCL),
        traits: Traits::BYTE_COMPILED | Traits::SAFE_INTERP_HIDDEN,
        arity: Arity::stepped(1, Arity::UNLIMITED, 2).with_also_exact(2),
        arg_roles: &[(0, ArgRole::Channel)],
        return_type: Some(TclType::String),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::FileIo,
            reads: true,
            writes: true,
            ..SideEffect::DEFAULT
        }]),
        options: CONFIGURE_OPTIONS,
        channel_configuration: Some(ChannelConfigurationSpec::EncodingTranslation),
        literal_argument_validator: Some(crate::channel_options::validate_fconfigure_configuration),
        option_prefix_words: 1,
        hover: Some(HoverSnippet {
            summary: "Set and get options on a channel.",
            synopsis: &[
                "fconfigure channelId",
                "fconfigure channelId optionName",
                "fconfigure channelId optionName value ?optionName value ...?",
            ],
            snippet: "With no optionName or value, returns a list of alternating option names and values for the channel. With optionName alone, returns that option's current value. With one or more optionName/value pairs, sets each option and returns the empty string. -blocking, -buffering, -buffersize, -encoding, -eofchar, and -translation apply to every channel; -profile is Tcl 9.0+; -nodelay/-keepalive only apply to socket channels (Tcl 9.0+) and -inputmode only to serial/console channels (Tcl 9.0+). Each channel type may also add its own options beyond this generic set — see socket(n) and open(n). Superseded by chan configure (Tcl 8.5+), which accepts the same syntax and options; fconfigure itself remains available as a compatibility form.",
            source: "Tcl fconfigure(n)",
            examples: "fconfigure stdout -buffering none\nfconfigure $sock -blocking 0\nset settings [fconfigure $chan]\nfconfigure $f -translation binary -eofchar {}",
            return_value: "A list of alternating option/value pairs, a single option's value, or the empty string, depending on how many arguments follow channelId.",
        }),
        forms: FORMS,
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use tcl_cmd_core::channel::ConfigOption;
    use tcl_dialect::DialectProfile;
    use tcl_registry::native_channel_options::resolve_fconfigure_option;

    #[test]
    fn runtime_options_are_resolved_from_the_active_registry_surface() {
        crate::install_test_surface();
        let tcl9 = DialectProfile::find("tcl9.0").expect("Tcl 9 profile");
        let tcl8 = DialectProfile::find("tcl8.6").expect("Tcl 8 profile");
        assert_eq!(
            resolve_fconfigure_option(tcl9, "-prof"),
            Ok(ConfigOption::Profile)
        );
        assert_eq!(
            resolve_fconfigure_option(tcl8, "-prof")
                .expect_err("Tcl 8 has no profile option")
                .message()
                .unwrap(),
            "bad option \"-prof\": should be one of -blocking, -buffering, -buffersize, -encoding, -eofchar, or -translation"
        );
    }
}
