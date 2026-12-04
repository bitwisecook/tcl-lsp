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

use super::{analyse, inlay_hints, whole_document_range};

fn parameter_hints(source: &str) -> Vec<(u32, String)> {
    super::super::install_surfaces();
    let analysis = analyse(source);
    inlay_hints(
        source,
        tcl_catalogue::profile_for_dialect("tcl8.6"),
        whole_document_range(source),
        Some(&analysis),
        None,
        false,
        true,
    )
    .into_iter()
    .map(|hint| (hint.position_character, hint.label))
    .collect()
}

fn labels(source: &str) -> Vec<String> {
    parameter_hints(source)
        .into_iter()
        .map(|(_, label)| label)
        .collect()
}

#[test]
fn synopsis_groups_rejoins_optional_flag_value() {
    assert_eq!(
        parameter_hints("string compare -nocase -length 3 aaa bbb"),
        [(33, "string1:".to_owned()), (37, "string2:".to_owned())],
    );
}

#[test]
fn param_names_skips_flags_and_keeps_positionals() {
    assert_eq!(labels("string compare aaa bbb"), ["string1:", "string2:"]);
}

#[test]
fn param_names_stops_at_varargs() {
    assert_eq!(labels("string cat a b c"), ["string1:"]);
}

#[test]
fn param_names_tags_optional_and_required() {
    assert_eq!(
        labels("puts -nonewline stdout hello"),
        ["channelId:", "string:"],
    );
}

#[test]
fn param_names_drops_flag_group_placeholders() {
    assert_eq!(labels("lsearch {a b} b"), ["list:", "pattern:"]);
    assert_eq!(labels("regsub a a b"), ["exp:", "string:", "subSpec:"]);
}

#[test]
fn param_names_skips_optional_varargs_flag_group_then_labels_positionals() {
    assert_eq!(labels("lset values replacement"), ["varName:", "newValue:"]);
    assert_eq!(
        labels("dict filter {a b} key a"),
        ["dictionaryValue:", "filterType:"],
    );
}

#[test]
fn select_prefers_required_trailing_positional() {
    assert_eq!(labels("puts hello"), ["string:"]);
    assert_eq!(labels("puts stderr hello"), ["channelId:", "string:"]);
}
