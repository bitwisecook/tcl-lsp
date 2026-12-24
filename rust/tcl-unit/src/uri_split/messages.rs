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

//! IRULE3103 wording.

use super::patterns::Component;
use super::{NORMALISED_OPTION, UriFamilies, UriGetter};

/// How a URI value is taken apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Use {
    /// A comparison or match by the named operator or command.
    Match(String, Component),
    /// `split` on these characters.
    Split(String),
    /// `string first` for this text.
    Search(String),
    /// A whole-query extraction by the named command.
    WholeQuery(String),
    /// A named parameter read by the named command.
    Parameter(String),
}

impl Use {
    pub(super) fn label(&self) -> &str {
        match self {
            Self::Match(label, _) => label,
            Self::Split(_) => "split",
            Self::Search(_) => "string first",
            Self::WholeQuery(command) | Self::Parameter(command) => command,
        }
    }
}

impl UriGetter {
    fn spelling(&self, command: &str) -> String {
        if self.normalised {
            format!("{command} {NORMALISED_OPTION}")
        } else {
            command.to_owned()
        }
    }

    fn sibling(&self, families: &UriFamilies, component: Component) -> Option<String> {
        self.sibling_command(families, component)
            .map(|command| self.spelling(command))
    }

    fn siblings(&self, families: &UriFamilies, joiner: &str) -> String {
        [Component::Path, Component::Query]
            .into_iter()
            .filter_map(|component| self.sibling(families, component))
            .collect::<Vec<_>>()
            .join(joiner)
    }
}

pub(super) fn describe(families: &UriFamilies, getter: &UriGetter, usage: &Use) -> String {
    match usage {
        Use::Match(label, component) => comparison(families, getter, label, *component),
        Use::Split(separators) => split(families, getter, separators),
        Use::Search(needle) => search(families, getter, needle),
        Use::WholeQuery(_) if getter.is_path => path_has_no_query(getter, false),
        Use::Parameter(_) => path_has_no_query(getter, true),
        Use::WholeQuery(command) => {
            let query = getter
                .sibling(families, Component::Query)
                .unwrap_or_default();
            let uri = getter.spelling(&getter.command);
            if getter.saved {
                capture_component(&uri, command, &query)
            } else {
                format!(
                    "{command} extracts the whole query from {uri}; use {query} to read that component directly."
                )
            }
        }
    }
}

fn path_has_no_query(getter: &UriGetter, parameter: bool) -> String {
    let path = &getter.command;
    let source = getter.spelling(if parameter {
        "HTTP::uri"
    } else {
        "HTTP::query"
    });
    match (getter.saved, parameter) {
        (true, true) => format!(
            "The saved {path} excludes the original request query. Capture [{source}] alongside the original getter whenever you save the path, and use the saved URI for named parameter lookup here."
        ),
        (true, false) => format!(
            "The saved {path} excludes the original request query. Capture [{source}] alongside the original getter whenever you save the path, and use the saved query here."
        ),
        (false, true) => format!(
            "{path} excludes the request query. Pass [{source}] to URI::query for named parameter lookup."
        ),
        (false, false) => {
            format!("{path} excludes the request query. Use [{source}] to read the full query.")
        }
    }
}

/// A getter read now can differ from the value saved earlier.
fn capture_component(uri: &str, label: &str, accessors: &str) -> String {
    format!(
        "{label} uses a saved {uri} value. Capture {accessors} alongside the original getter and use the saved component here."
    )
}

fn split(families: &UriFamilies, getter: &UriGetter, separators: &str) -> String {
    let uri = getter.spelling(&getter.command);
    let query = getter.sibling(families, Component::Query);
    let both = getter.siblings(families, " and ");
    let on_question = separators.contains('?');
    let on_ampersand = separators.contains('&');
    let presence = query
        .as_deref()
        .filter(|_| on_question)
        .map_or_else(String::new, |query| {
            let value = if getter.saved { "saved URI" } else { "URI" };
            format!(
                " Keep the {value} when distinguishing an absent query from an explicit empty query. An empty value from {query} can represent either case."
            )
        });
    if getter.saved {
        let accessors = if on_question {
            Some(both.clone())
        } else {
            query.clone()
        };
        if let Some(accessors) = accessors {
            return capture_component(&uri, "split", &accessors) + &presence;
        }
    }
    match (on_question, query) {
        (true, _) if on_ampersand => format!(
            "Splitting {uri} on '?' and '&' to decompose the request; use {both} for clearer, more efficient URI handling.{presence}"
        ),
        (true, _) => format!(
            "Splitting {uri} on '?' to extract path or query; use {both} instead for clearer, more efficient URI decomposition.{presence}"
        ),
        (false, Some(query)) => format!(
            "Splitting {uri} on '&' to parse query parameters; use {query} to obtain the query string directly, then split on '&' if needed."
        ),
        (false, None) => format!(
            "Splitting {uri} on '&' to parse query parameters; consider using the query-string accessor directly."
        ),
    }
}

fn comparison(
    families: &UriFamilies,
    getter: &UriGetter,
    label: &str,
    component: Component,
) -> String {
    let uri = getter.spelling(&getter.command);
    let Some(accessor) = getter.sibling(families, component) else {
        return format!(
            "{uri} used with {label}; consider using {} for more precise matching.",
            getter.siblings(families, " or ")
        );
    };
    if getter.saved {
        return capture_component(&uri, label, &accessor);
    }
    match component {
        Component::Path => format!(
            "{uri} used with {label} on a path-like pattern; use {accessor} instead for clearer intent and to avoid query-string interference."
        ),
        Component::Query => format!(
            "{uri} used with {label} on a query-like pattern; use {accessor} instead for direct access to the query string."
        ),
    }
}

fn search(families: &UriFamilies, getter: &UriGetter, needle: &str) -> String {
    let uri = getter.spelling(&getter.command);
    let accessors = getter.siblings(families, " and ");
    let advice = if getter.saved {
        format!("capture {accessors} alongside the original getter")
    } else {
        format!("use {accessors} to read the components directly")
    };
    let presence = if needle == "?" {
        " Keep the full URI when checking for an explicit empty query."
    } else {
        ""
    };
    format!("If this search for '{needle}' in {uri} decomposes the URI, {advice}.{presence}")
}
