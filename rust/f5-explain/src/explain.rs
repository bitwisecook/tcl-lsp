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

//! The `explain` verb — resolve and describe the plan for a virtual or pool.
//!
//! Model-based: it parses with `tcl-bigip`, resolves short names via
//! `resolve_name`, and walks each object's canonical JSON (`canon_fields`) to
//! render profiles / iRules / persistence / SNAT / pool sections.

use std::collections::{BTreeSet, HashMap};

use bigip_conf::object_names::{ObjectNamePolicy, object_name_candidates};
use bigip_conf::parser::BigipConfig;
use serde::Serialize;
use serde_json::Value;
use tcl_registry::facts::FactView;

/// Closed vocabulary of object kinds `f5 explain` resolves against. Threaded
/// through [`Model::inv`]/[`Model::get`]/[`Model::resolve`] and the
/// `kind_hint` walker in [`compute_explain`] instead of comparing `&str` values
/// against string literals at each site.
///
/// A similar but non-identical `(module, object_type)` vocabulary exists in
/// `f5-cli/src/commands/diff.rs`'s `SPECIALISED`: it has three more members
/// and a different shape, and is not interchangeable with this one.
///
/// `ExplainReport::kind` / `ExplainJson::kind` (the JSON/text report's `kind`
/// field) stay `String` — that's the serialised wire output — populated via
/// [`ExplainKind::as_str`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExplainKind {
    Virtual,
    Pool,
    Profile,
    Persistence,
    Rule,
    SnatPool,
}

impl ExplainKind {
    const fn as_str(self) -> &'static str {
        match self {
            ExplainKind::Virtual => "virtual",
            ExplainKind::Pool => "pool",
            ExplainKind::Profile => "profile",
            ExplainKind::Persistence => "persistence",
            ExplainKind::Rule => "rule",
            ExplainKind::SnatPool => "snatpool",
        }
    }
}

impl std::str::FromStr for ExplainKind {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "virtual" => Ok(ExplainKind::Virtual),
            "pool" => Ok(ExplainKind::Pool),
            "profile" => Ok(ExplainKind::Profile),
            "persistence" => Ok(ExplainKind::Persistence),
            "rule" => Ok(ExplainKind::Rule),
            "snatpool" => Ok(ExplainKind::SnatPool),
            _ => Err(()),
        }
    }
}

/// Map a `Placed.table_name` to the kinds explain resolves against.
fn table_to_kind(table: &str) -> Option<ExplainKind> {
    match table {
        "virtual_servers" => Some(ExplainKind::Virtual),
        "pools" => Some(ExplainKind::Pool),
        "profiles" => Some(ExplainKind::Profile),
        "persistence" => Some(ExplainKind::Persistence),
        "rules" => Some(ExplainKind::Rule),
        "snat_pools" => Some(ExplainKind::SnatPool),
        _ => None,
    }
}

/// Per-config ordered inventories (source order), so `resolve_name`'s suffix
/// fallback picks a deterministic key.
struct Model {
    default_partition: String,
    by_kind: HashMap<ExplainKind, Vec<(String, Value)>>,
}

impl Model {
    fn build(cfg: &BigipConfig) -> Self {
        let mut by_kind: HashMap<ExplainKind, Vec<(String, Value)>> = HashMap::new();
        for placed in &cfg.objects {
            if let Some(kind) = table_to_kind(placed.table_name) {
                by_kind
                    .entry(kind)
                    .or_default()
                    .push((placed.full_path.clone(), placed.object.canon_fields()));
            }
        }
        Self {
            default_partition: cfg.default_partition.clone(),
            by_kind,
        }
    }

    fn inv(&self, kind: ExplainKind) -> &[(String, Value)] {
        self.by_kind.get(&kind).map_or(&[][..], Vec::as_slice)
    }

    fn get(&self, kind: ExplainKind, path: &str) -> Option<&Value> {
        self.inv(kind)
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, v)| v)
    }

    fn resolve(&self, kind: ExplainKind, name: &str) -> Option<String> {
        resolve_name(name, self.inv(kind), &self.default_partition)
    }
}

/// Resolve a possibly-short name to a full path.
fn resolve_name(name: &str, inv: &[(String, Value)], default_partition: &str) -> Option<String> {
    let policy = if name.starts_with('/') {
        ObjectNamePolicy::Exact
    } else {
        ObjectNamePolicy::Configuration { default_partition }
    };
    object_name_candidates(
        name,
        inv.iter().map(|(path, _)| (path.as_str(), path)),
        policy,
    )
    .first_in_order()
    .map(ToOwned::to_owned)
}

/// The `"v"` payloads of a `BigipList`-shaped canonical field.
fn list_items(field: Option<&Value>) -> Vec<&Value> {
    field
        .and_then(|f| f.get("L"))
        .and_then(|l| l.get("items"))
        .and_then(Value::as_array)
        .map_or_default(|arr| arr.iter().filter_map(|it| it.get("v")).collect())
}

fn non_empty_str(field: Option<&Value>) -> Option<&str> {
    field.and_then(Value::as_str).filter(|s| !s.is_empty())
}

type Section = (&'static str, Vec<String>);

// One straight-line builder appending each config section in report order;
// splitting it would scatter the virtual-server layout.
#[allow(clippy::too_many_lines)]
fn explain_virtual(model: &Model, vs: &Value, facts: FactView<'_>) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();

    let dest = match vs.get("destination") {
        None | Some(Value::Null) => "(none)".to_owned(),
        Some(d) => d
            .get("s")
            .and_then(Value::as_str)
            .map_or_else(|| "(none)".to_owned(), str::to_owned),
    };
    sections.push(("destination", vec![dest]));

    let mut profiles = Vec::new();
    for v in list_items(vs.get("profiles")) {
        let Some(pref) = v
            .get("d")
            .and_then(|d| d.get("path"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let resolved = model
            .resolve(ExplainKind::Profile, pref)
            .unwrap_or_else(|| pref.to_owned());
        if let Some(profile) = model.get(ExplainKind::Profile, &resolved) {
            let ptype = profile
                .get("profile_type")
                .and_then(|t| t.get("e"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_lowercase();
            profiles.push(format!("{resolved} ({ptype})"));
        } else {
            profiles.push(format!("{pref} (unresolved)"));
        }
    }
    sections.push(("profiles", or_none(profiles)));

    let mut rules = Vec::new();
    for v in list_items(vs.get("rules")) {
        let Some(rref) = v.as_str() else { continue };
        let resolved = model
            .resolve(ExplainKind::Rule, rref)
            .unwrap_or_else(|| rref.to_owned());
        if let Some(rule) = model.get(ExplainKind::Rule, &resolved) {
            let body = rule.get("source").and_then(Value::as_str);
            let loc = count_irule_lines(body.unwrap_or(""));
            let inventory = body
                .map_or(tcl_irules::IrulesWhenSourceInventory::Unavailable, |body| {
                    tcl_irules::when_source_inventory_with_facts(body, facts)
                });
            let event_str = source_event_summary(inventory);
            rules.push(format!("{resolved} — {loc} loc; events: {event_str}"));
        } else {
            rules.push(format!("{rref} (unresolved)"));
        }
    }
    sections.push(("iRules", or_none(rules)));

    let mut persist = Vec::new();
    for v in list_items(vs.get("persist")) {
        let Some(pref) = v
            .get("d")
            .and_then(|d| d.get("path"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let resolved = model
            .resolve(ExplainKind::Persistence, pref)
            .unwrap_or_else(|| pref.to_owned());
        if let Some(prof) = model.get(ExplainKind::Persistence, &resolved) {
            let ptype = prof
                .get("persistence_type")
                .and_then(Value::as_str)
                .unwrap_or("");
            persist.push(format!("{resolved} ({ptype})"));
        } else {
            persist.push(format!("{pref} (unresolved)"));
        }
    }
    sections.push(("persistence", or_none(persist)));

    let mut snat = Vec::new();
    if let Some(snatpool) = non_empty_str(vs.get("snatpool")) {
        let resolved = model
            .resolve(ExplainKind::SnatPool, snatpool)
            .unwrap_or_else(|| snatpool.to_owned());
        if let Some(sp) = model.get(ExplainKind::SnatPool, &resolved) {
            let members = list_items(sp.get("members")).len();
            snat.push(format!("snatpool {resolved} ({members} member(s))"));
        } else {
            snat.push(format!("snatpool {snatpool} (unresolved)"));
        }
    }
    if let Some(sat) = non_empty_str(vs.get("source_address_translation")) {
        snat.push(format!("translation: {sat}"));
    }
    sections.push(("SNAT", or_none(snat)));

    let mut pool_lines = Vec::new();
    if let Some(pool) = non_empty_str(vs.get("pool")) {
        if let Some(resolved) = model.resolve(ExplainKind::Pool, pool) {
            if let Some(p) = model.get(ExplainKind::Pool, &resolved) {
                pool_lines = explain_pool_lines(p);
            }
        } else {
            pool_lines = vec![format!("{pool} (unresolved)")];
        }
    }
    sections.push(("default pool", or_none(pool_lines)));

    sections
}

/// Source declaration labels, never an installed or executed handler census.
fn source_event_summary(inventory: tcl_irules::IrulesWhenSourceInventory) -> String {
    let tcl_irules::IrulesWhenSourceInventory::Available(inventory) = inventory else {
        return "(event inventory unavailable)".to_owned();
    };
    let events: BTreeSet<&str> = inventory
        .declarations()
        .iter()
        .map(tcl_irules::OriginalIrulesWhenDeclaration::event)
        .collect();
    if events.is_empty() {
        return if inventory.is_complete() {
            "(no when blocks)".to_owned()
        } else {
            "(event inventory unavailable)".to_owned()
        };
    }
    let names = events.into_iter().collect::<Vec<_>>().join(", ");
    if inventory.is_complete() {
        names
    } else {
        format!("{names} (additional source declarations unavailable)")
    }
}

fn explain_pool_lines(pool: &Value) -> Vec<String> {
    let full_path = pool.get("full_path").and_then(Value::as_str).unwrap_or("");
    let lbm = non_empty_str(pool.get("load_balancing_mode")).unwrap_or("round-robin");
    let mut lines = vec![format!("{full_path} ({lbm})")];
    if let Some(mon) = non_empty_str(pool.get("monitor")) {
        lines.push(format!("  pool monitor: {mon}"));
    }
    for v in list_items(pool.get("members")) {
        use std::fmt::Write as _;
        let d = v.get("d");
        let name = d
            .and_then(|d| d.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let mut line = format!("  member {name}");
        if let Some(addr) = d
            .and_then(|d| d.get("address"))
            .and_then(|a| a.get("s"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            let _ = write!(line, " addr={addr}");
        }
        if let Some(port) = d.and_then(|d| d.get("port")).and_then(Value::as_i64)
            && port != 0
        {
            let _ = write!(line, " port={port}");
        }
        if let Some(mon) = non_empty_str(d.and_then(|d| d.get("monitor"))) {
            let _ = write!(line, " monitor={mon}");
        }
        lines.push(line);
    }
    lines
}

fn or_none(items: Vec<String>) -> Vec<String> {
    if items.is_empty() {
        vec!["(none)".to_owned()]
    } else {
        items
    }
}

/// Count non-blank, non-comment lines.
fn count_irule_lines(body: &str) -> usize {
    body.lines()
        .filter(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('#')
        })
        .count()
}

#[derive(Serialize)]
struct SectionJson {
    heading: &'static str,
    lines: Vec<String>,
}

#[derive(Serialize)]
struct ExplainJson {
    target: String,
    kind: String,
    found: bool,
    sections: Vec<SectionJson>,
}

/// An explanation of a virtual server or pool.
pub struct ExplainReport {
    target: String,
    kind: String,
    found: bool,
    sections: Vec<Section>,
}

impl ExplainReport {
    /// Whether a virtual server or pool resolved.
    #[must_use]
    pub const fn found(&self) -> bool {
        self.found
    }

    /// Render the report under its resolved object path.
    #[must_use]
    pub fn to_text(&self, config: &BigipConfig, kind: Option<ExplainKind>) -> String {
        format_text(self, &full_path_of(self, config, kind))
    }

    /// Encode the report with the stable explain JSON field ordering.
    ///
    /// # Errors
    /// Returns any JSON serialisation error.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&ExplainJson {
            target: self.target.clone(),
            kind: self.kind.clone(),
            found: self.found,
            sections: self
                .sections
                .iter()
                .map(|(heading, lines)| SectionJson {
                    heading,
                    lines: lines.clone(),
                })
                .collect(),
        })
    }
}

/// Resolve an object and report its configured relationships.
#[must_use]
pub fn compute_explain(
    cfg: &BigipConfig,
    target: &str,
    kind_hint: Option<ExplainKind>,
    facts: FactView<'_>,
) -> ExplainReport {
    let model = Model::build(cfg);

    let resolved = if kind_hint.is_none() || kind_hint == Some(ExplainKind::Virtual) {
        model
            .resolve(ExplainKind::Virtual, target)
            .and_then(|p| model.get(ExplainKind::Virtual, &p).cloned())
            .map(|vs| (ExplainKind::Virtual, vs))
    } else {
        None
    }
    .or_else(|| {
        if kind_hint.is_none() || kind_hint == Some(ExplainKind::Pool) {
            model
                .resolve(ExplainKind::Pool, target)
                .and_then(|p| model.get(ExplainKind::Pool, &p).cloned())
                .map(|pool| (ExplainKind::Pool, pool))
        } else {
            None
        }
    });

    let Some((actual_kind, obj)) = resolved else {
        return ExplainReport {
            target: target.to_owned(),
            kind: kind_hint.map_or_else(|| "?".to_owned(), |k| k.as_str().to_owned()),
            found: false,
            sections: Vec::new(),
        };
    };

    let sections = if actual_kind == ExplainKind::Virtual {
        explain_virtual(&model, &obj, facts)
    } else {
        vec![("pool", explain_pool_lines(&obj))]
    };

    ExplainReport {
        target: target.to_owned(),
        kind: actual_kind.as_str().to_owned(),
        found: true,
        sections,
    }
}

fn full_path_of(
    report: &ExplainReport,
    cfg: &BigipConfig,
    kind_hint: Option<ExplainKind>,
) -> String {
    // Re-resolve to recover the matched object's full_path for the header.
    let model = Model::build(cfg);
    let target = &report.target;
    if (kind_hint.is_none() || kind_hint == Some(ExplainKind::Virtual))
        && report.kind == ExplainKind::Virtual.as_str()
        && let Some(p) = model.resolve(ExplainKind::Virtual, target)
    {
        return p;
    }
    if report.kind == ExplainKind::Pool.as_str()
        && let Some(p) = model.resolve(ExplainKind::Pool, target)
    {
        return p;
    }
    target.clone()
}

fn format_text(report: &ExplainReport, full_path: &str) -> String {
    if !report.found {
        return format!("no virtual or pool found for {}", py_repr(&report.target));
    }
    let mut lines: Vec<String> = vec![
        format!("explain {}: {full_path}", report.kind),
        String::new(),
    ];
    for (heading, items) in &report.sections {
        lines.push(format!("  {heading}:"));
        for item in items {
            lines.push(format!("    {item}"));
        }
        lines.push(String::new());
    }
    lines.join("\n").trim_end().to_owned()
}

/// Render a string in repr form (only the simple, quote-free path
/// is needed for the not-found message).
fn py_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    format!("{quote}{s}{quote}")
}
