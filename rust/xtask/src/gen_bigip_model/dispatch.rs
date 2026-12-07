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

//! Typed dispatch and strict header projections of the historical BIG-IP parser.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use anyhow::{Context, Result, bail, ensure};
use tcl_bigip_schema::BigipRegistry;

mod profile_families;

use super::parsers::function_name;
use super::placements::variant_name;
use crate::util::format_rust;

const TEMPLATE: &str = include_str!("dispatch.rs.in");
const SCHEMA_TEMPLATE: &str = include_str!("dispatch-schema.rs.in");
const GENERATED_HEADER: &str = "// @generated — do not edit.";
const TYPED_GROUPS: [(&str, &str, &str); 3] = [
    ("named", "NamedRoute", "NAMED"),
    ("singleton", "SingletonRoute", "SINGLETON"),
    ("ltm", "LtmRoute", "LTM"),
];
const WIDTHS: [(usize, &str); 3] = [(2, "TWO"), (3, "THREE"), (4, "FOUR")];

#[derive(PartialOrd, Ord, PartialEq, Eq)]
struct Route<'a> {
    group: &'a str,
    module: &'a str,
    object_type: &'a str,
    table: &'a str,
    model: &'a str,
}

fn rows(text: &str) -> impl Iterator<Item = (usize, Vec<&str>)> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            let content = line.trim_start();
            !content.is_empty() && !content.starts_with('#')
        })
        .map(|(index, line)| (index + 1, line.split('\t').collect()))
}

fn schema_header(registry: &BigipRegistry, kind: &str) -> Result<(&'static str, &'static str)> {
    let spec = registry
        .get(kind)
        .with_context(|| format!("unknown BIG-IP dispatch kind {kind:?}"))?;
    let &[header] = spec.header_types else {
        bail!("expected a single schema header for {kind:?}");
    };
    Ok(header)
}

fn valid_word(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn object_width(object_type: &str) -> Result<usize> {
    ensure!(
        object_type.split(' ').all(valid_word),
        "invalid BIG-IP dispatch object type {object_type:?}"
    );
    let width = object_type.split(' ').count();
    ensure!(width <= 4, "BIG-IP strict object type exceeds four words");
    Ok(width)
}

fn read_route<'a>(
    registry: &BigipRegistry,
    fields: &[&'a str],
    placements: &HashMap<&str, &'a str>,
) -> Result<Route<'a>> {
    let (group, table, module, object_type) = match *fields {
        [group, table, "kind", kind] => {
            let (module, object_type) = schema_header(registry, kind)?;
            (group, table, module, object_type)
        }
        [group, table, "historical", module, object_type] => (group, table, module, object_type),
        _ => bail!("expected a route group, placement table and header selector"),
    };
    ensure!(
        group == "minimal" || TYPED_GROUPS.iter().any(|&(name, _, _)| group == name),
        "unknown BIG-IP dispatch group {group:?}"
    );
    ensure!(
        valid_word(module),
        "invalid BIG-IP dispatch module {module:?}"
    );
    ensure!(
        group != "ltm" || module == "ltm",
        "LTM route outside its module"
    );
    object_width(object_type)?;
    let &model = placements
        .get(table)
        .with_context(|| format!("unknown BIG-IP dispatch placement {table:?}"))?;
    ensure!(
        (group == "minimal") == (model == "BigipMinimalObject") && model != "BigipGenericObject",
        "unsupported BIG-IP dispatch payload {model:?} for {group:?} route"
    );
    Ok(Route {
        group,
        module,
        object_type,
        table,
        model,
    })
}

fn read_routes<'a>(
    registry: &BigipRegistry,
    input: &'a str,
    placements: &[(&str, &'a str)],
) -> Result<Vec<Route<'a>>> {
    let placements = placements.iter().copied().collect();
    let mut routes = Vec::new();
    let mut seen = BTreeSet::new();
    for (number, fields) in rows(input) {
        let route = read_route(registry, &fields, &placements)
            .with_context(|| format!("BIG-IP dispatch route row {number}"))?;
        let key = (route.group, route.module, route.object_type);
        ensure!(
            seen.insert(key),
            "duplicate BIG-IP dispatch route {key:?} on row {number}"
        );
        routes.push(route);
    }
    routes.sort_unstable();
    Ok(routes)
}

struct HeaderWidth<'a> {
    width: usize,
    object_type: &'a str,
    before: Option<&'a str>,
}

fn read_width<'a>(registry: &BigipRegistry, fields: &[&'a str]) -> Result<HeaderWidth<'a>> {
    let (width, object_type, before) = match *fields {
        [width, "kind", kind] => (width, schema_header(registry, kind)?.1, None),
        [width, "historical", object_type] => (width, object_type, None),
        [width, "kind", kind, "before", anchor] => (
            width,
            schema_header(registry, kind)?.1,
            Some(schema_header(registry, anchor)?.1),
        ),
        _ => bail!("expected a width and header selector"),
    };
    let width = width.parse()?;
    ensure!(
        (2..=4).contains(&width) && object_width(object_type)? == width,
        "unexpected BIG-IP strict header width for {object_type:?}"
    );
    Ok(HeaderWidth {
        width,
        object_type,
        before,
    })
}

fn render_widths(registry: &BigipRegistry, input: &str, routes: &[Route<'_>]) -> Result<String> {
    let mut widths: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for route in routes {
        let width = object_width(route.object_type)?;
        if width > 1 {
            widths.entry(width).or_default().insert(route.object_type);
        }
    }
    let mut before = BTreeMap::new();
    for (number, fields) in rows(input) {
        let HeaderWidth {
            width,
            object_type,
            before: anchor,
        } = read_width(registry, &fields)
            .with_context(|| format!("BIG-IP strict header row {number}"))?;
        ensure!(
            widths.entry(width).or_default().insert(object_type),
            "duplicate BIG-IP strict header {object_type:?} on row {number}"
        );
        if let Some(anchor) = anchor {
            before.insert(object_type, anchor);
        }
    }
    for (&object_type, &anchor) in &before {
        ensure!(
            widths
                .get(&object_width(object_type)?)
                .is_some_and(|words| words.contains(anchor))
                && !before.contains_key(anchor),
            "invalid BIG-IP strict header order for {object_type:?} before {anchor:?}"
        );
    }

    let mut output = String::new();
    for (width, name) in WIDTHS {
        let words = widths
            .get(&width)
            .with_context(|| format!("missing BIG-IP width {width}"))?;
        let mut words: Vec<_> = words.iter().copied().collect();
        words.sort_unstable_by_key(|&word| {
            before
                .get(word)
                .map_or((word, true, word), |&anchor| (anchor, false, word))
        });
        let _ = writeln!(output, "const {name}_WORD_TYPES: &[&str] = &[");
        for object_type in words {
            let _ = writeln!(output, "    {object_type:?},");
        }
        output.push_str("];\n");
    }
    Ok(output)
}

fn route_name(table: &str) -> String {
    let mut name = String::new();
    for word in table.split('_') {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            name.push(first.to_ascii_uppercase());
            name.push_str(chars.as_str());
        }
    }
    name
}

fn write_typed_group(
    schema: &mut String,
    arms: &mut String,
    routes: &[Route<'_>],
    group: &str,
    route_type: &str,
    constant: &str,
) -> Result<()> {
    let _ = writeln!(
        schema,
        "\n/// Typed `{group}` dispatch routes.\n#[derive(Clone, Copy, Debug, Eq, PartialEq)]\npub enum {route_type} {{",
    );
    let mut rows = String::new();
    let mut identifiers = BTreeSet::new();
    for route in routes.iter().filter(|route| route.group == group) {
        let Route {
            module,
            object_type,
            table,
            model,
            ..
        } = route;
        let id = route_name(table);
        ensure!(
            identifiers.insert(id.clone()),
            "duplicate BIG-IP route identifier {id}"
        );
        let _ = writeln!(schema, "    /// Place in `{table}`.\n    {id},");
        let _ = writeln!(
            rows,
            "    (({module:?}, {object_type:?}), {route_type}::{id}),",
        );
        let variant = variant_name(model);
        let parser = function_name(model);
        let _ = writeln!(
            arms,
            "        {route_type}::{id} => ({table:?}, ModelObject::{variant}({parser}(full_path, body, range))),",
        );
    }
    ensure!(
        !rows.is_empty(),
        "missing BIG-IP dispatch routes for {group}"
    );
    let _ = writeln!(
        schema,
        "}}\n\nconst {constant}_ROUTES: &[RouteRow<{route_type}>] = &["
    );
    schema.push_str(&rows);
    schema.push_str("];\n");
    Ok(())
}

pub(super) fn render(
    registry: &BigipRegistry,
    widths: &str,
    routes: &str,
    placements: &[(&str, &str)],
) -> Result<(String, String)> {
    let routes = read_routes(registry, routes, placements)?;
    let widths = render_widths(registry, widths, &routes)?;
    let profiles = profile_families::render(registry)?;
    let mut model = TEMPLATE.replace("@GENERATED_HEADER@", GENERATED_HEADER);
    let mut schema = String::from("const MINIMAL_ROUTES: &[RouteRow<&str>] = &[\n");
    for Route {
        module,
        object_type,
        table,
        ..
    } in routes.iter().filter(|route| route.group == "minimal")
    {
        let _ = writeln!(schema, "    (({module:?}, {object_type:?}), {table:?}),");
    }
    schema.push_str("];\n");
    for (group, route_type, constant) in TYPED_GROUPS {
        let mut arms = String::new();
        write_typed_group(&mut schema, &mut arms, &routes, group, route_type, constant)?;
        model = model.replace(&format!("@{constant}@"), arms.trim_end());
    }
    let schema = SCHEMA_TEMPLATE
        .replace("@GENERATED_HEADER@", GENERATED_HEADER)
        .replace("@WIDTHS@", widths.trim_end())
        .replace("@ROUTES@", schema.trim_end())
        .replace("@PROFILE_TYPES@", profiles.trim_end());
    Ok((format_rust(&model)?, format_rust(&schema)?))
}
