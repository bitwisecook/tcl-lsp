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

//! End-to-end golden differential test for the time/date-category builtins.
//!
//! The pipeline (parse → evaluate against a JSON-backed root →
//! `output::render`) checked against the query DSL fixtures captured in
//! `tests/fixtures/time.json`. For each `(query, input, mode)` the Rust
//! output (or `error:` message) must match the expected value exactly.
//! Self-contained — no external reference at test time.
//!
//! `TZ=UTC` is pinned for every case (via `temp_env`) so the timezone-aware
//! builtins (`localtime` / `mktime` / `strftime`) are deterministic, matching
//! the `TZ=UTC` the generator pins. The non-deterministic `now` builtin is
//! excluded from the fixture; its type/range is asserted separately here and
//! in a `time_dt.rs` unit test.

use indexmap::IndexMap;
use serde_json::Value as J;
use tcl_bigip_query::eval::{EvalContext, Root, evaluate};
use tcl_bigip_query::output::render;
use tcl_bigip_query::parser::parse_query;
use tcl_bigip_query::value::Value;

fn json_to_value(j: &J) -> Value {
    match j {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Int(i)
            } else if let Some(u) = n.as_u64() {
                Value::Int(i64::try_from(u).unwrap_or(i64::MAX))
            } else {
                Value::Float(n.as_f64().unwrap())
            }
        }
        J::String(s) => Value::Str(s.clone()),
        J::Array(items) => Value::List(items.iter().map(json_to_value).collect()),
        J::Object(map) => {
            let mut m = IndexMap::new();
            for (k, v) in map {
                m.insert(k.clone(), json_to_value(v));
            }
            Value::Object(m)
        }
    }
}

fn run(query: &str, input: &J, mode: &str) -> Result<String, String> {
    let data = json_to_value(input);
    let root = Root::json("data.json", data);
    let mut ctx = EvalContext::new(root);
    let prog = parse_query(query).map_err(|e| e.to_string())?;
    let values = evaluate(&prog, &mut ctx).map_err(|e| e.to_string())?;
    render(&values, mode).map_err(|e| e.to_string())
}

#[test]
fn time_builtins() {
    let raw = include_str!("../fixtures/time.json");
    let cases: J = serde_json::from_str(raw).expect("fixture is valid JSON");
    let cases = cases.as_array().expect("fixture is an array");
    assert!(!cases.is_empty(), "fixture is empty");

    let mut failures = Vec::new();
    for case in cases {
        let query = case["query"].as_str().unwrap();
        let mode = case["mode"].as_str().unwrap();
        let kind = case["kind"].as_str().unwrap();
        let expected = case["output"].as_str().unwrap();
        // Pin `TZ=UTC` so the timezone-aware builtins match the generator.
        let got = temp_env::with_var("TZ", Some("UTC"), || run(query, &case["input"], mode));
        let ok = match (kind, &got) {
            ("ok", Ok(out)) => out == expected,
            ("err", Err(msg)) => msg == expected,
            _ => false,
        };
        if !ok {
            failures.push(format!(
                "query={query:?} mode={mode} kind={kind}\n  expected: {expected:?}\n  got:      {got:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} / {} time cases mismatched:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
fn now_returns_a_finite_recent_float() {
    // `now` is non-deterministic and excluded from the fixture; assert its
    // shape here too (mirrors the `time_dt.rs` unit test) so the end-to-end
    // pipeline exercises it.
    let out = temp_env::with_var("TZ", Some("UTC"), || {
        run("now", &J::Null, "json").expect("now() evaluates")
    });
    // `json` mode renders the single float on its own line inside a list.
    let trimmed = out.trim();
    let inner = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
    let value: f64 = inner.parse().expect("now() renders a float literal");
    assert!(value.is_finite(), "now() must be finite, got {value}");
    assert!(value > 1.6e9, "now() must be after 2020, got {value}");
}
