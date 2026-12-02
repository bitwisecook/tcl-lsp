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

#[cfg(test)]
mod tests {
    use tcl_registry::prelude::*;
    use tcl_registry::spec::CommandSpec;

    fn spec() -> CommandSpec {
        tcl_lib_http::command_specs()
            .into_iter()
            .find(|s| s.name == "http::geturl")
            .unwrap()
    }
    use tcl_dialect::model::SpecSurface;

    /// The four callbacks and their measured appended arities.
    #[test]
    fn the_callbacks_carry_their_measured_appended_arity() {
        let spec = spec();
        let arity = |name: &str| {
            spec.options
                .iter()
                .find(|option| option.name == name)
                .map(OptionSpec::value_appended_arity)
        };
        assert_eq!(arity("-command"), Some(AppendedArity::Exactly(1)));
        assert_eq!(arity("-handler"), Some(AppendedArity::Exactly(2)));
        assert_eq!(arity("-progress"), Some(AppendedArity::Exactly(3)));
        assert_eq!(arity("-queryprogress"), Some(AppendedArity::Exactly(3)));
        for name in ["-command", "-handler", "-progress", "-queryprogress"] {
            assert_eq!(
                spec.options
                    .iter()
                    .find(|option| option.name == name)
                    .and_then(OptionSpec::value_script_timing),
                Some(ScriptTiming::Deferred),
                "{name} runs from the event loop",
            );
        }
    }

    /// The release deltas the four bundled Tcl trees prove.
    #[test]
    fn the_release_deltas_match_the_bundled_trees() {
        let spec = spec();
        let gate = |name: &str| {
            spec.options
                .iter()
                .find(|option| option.name == name)
                .map(|option| option.surface)
        };
        // The 8.4 base set: no gate of their own.
        for name in ["-binary", "-channel", "-command", "-handler", "-headers"] {
            assert_eq!(gate(name), Some(None), "{name} exists in http 2.5.8");
        }
        // 8.5's http 2.7.13 additions.
        for name in ["-keepalive", "-method", "-myaddr", "-protocol", "-strict"] {
            assert_eq!(
                gate(name),
                Some(Some(SpecSurface::TCL85_PLUS)),
                "{name} arrived with http 2.7.13 (tcl8.5)",
            );
        }
        // 9.0's http 2.10.2 addition.
        assert_eq!(
            gate("-guesstype"),
            Some(Some(SpecSurface::TCL90_PLUS)),
            "-guesstype arrived with http 2.10.2 (tcl9.0)",
        );
    }

    /// The credential and network-sink facts survive the option table,
    /// and `-query`/`-querychannel` keep their documented conflict.
    #[test]
    fn the_security_facts_and_the_conflict_are_declared() {
        let spec = spec();
        assert_eq!(spec.taint_network_sink_args, Some(&[0][..]));
        assert_eq!(spec.credential_options, &["-headers"]);
        assert_eq!(spec.option_relations.len(), 3);
        assert_eq!(
            spec.option_relations[0].describe(),
            "option_conflict {-query -querychannel}",
        );
    }

    /// Exactly the 20 options `geturl`'s own `set options {…}` list names
    /// under 9.0, and no invented ones.
    #[test]
    fn the_option_table_is_the_sources_option_list() {
        let mut names: Vec<&str> = spec().options.iter().map(|option| option.name).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "-binary",
                "-blocksize",
                "-channel",
                "-command",
                "-guesstype",
                "-handler",
                "-headers",
                "-keepalive",
                "-method",
                "-myaddr",
                "-progress",
                "-protocol",
                "-query",
                "-queryblocksize",
                "-querychannel",
                "-queryprogress",
                "-strict",
                "-timeout",
                "-type",
                "-validate",
            ],
        );
    }
}
