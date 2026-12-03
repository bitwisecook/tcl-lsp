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

use tcl_lexer::{LexerConfig, LineIndex};
use tcl_lsp_core::refactor::{
    DataGroupDefinition, Refactoring, data_group_tcl, extract_to_datagroup,
    extract_to_datagroup_from_if, extract_to_datagroup_from_switch,
};
use tcl_registry::CommandRegistry;

fn reg() -> std::sync::Arc<CommandRegistry> {
    tcl_registry::model::resolve_environment("f5-irules")
        .default_context_registry()
        .commands()
        .clone()
}
fn config() -> LexerConfig {
    LexerConfig::from_grammar(tcl_registry::model::resolve_environment("f5-irules").grammar())
}
fn if_dg(source: &str, name: &str) -> Option<Refactoring> {
    extract_to_datagroup_from_if(
        source,
        0,
        name,
        reg().facts(),
        &LineIndex::new(source),
        config(),
    )
}
fn switch_dg(source: &str, name: &str) -> Option<Refactoring> {
    extract_to_datagroup_from_switch(
        source,
        0,
        name,
        reg().facts(),
        &LineIndex::new(source),
        config(),
    )
}
fn dg(action: &Refactoring) -> &DataGroupDefinition {
    action.data_group.as_ref().expect("data group")
}

#[test]
fn if_chain_string_membership() {
    crate::install_surfaces();
    let source = "if {$host eq \"a.com\"} {\n    pool web_pool\n} elseif {$host eq \"b.com\"} {\n    pool web_pool\n} elseif {$host eq \"c.com\"} {\n    pool web_pool\n}";
    let r = if_dg(source, "allowed_hosts").expect("result");
    let g = dg(&r);
    assert_eq!(g.value_type, "string");
    assert_eq!(g.name, "allowed_hosts");
    assert_eq!(g.records.len(), 3);
    assert!(g.records.contains(&("a.com".to_owned(), String::new())));
    let tcl = data_group_tcl(g);
    assert!(tcl.contains("type string"));
    let applied = r.try_apply(source).unwrap();
    assert!(applied.contains("class match"), "{applied:?}");
    assert!(applied.contains("allowed_hosts"));
}

#[test]
fn if_chain_ip_addresses() {
    crate::install_surfaces();
    let source = "if {$addr eq \"10.0.0.0/8\"} {\n    drop\n} elseif {$addr eq \"172.16.0.0/12\"} {\n    drop\n} elseif {$addr eq \"192.168.0.0/16\"} {\n    drop\n}";
    let r = if_dg(source, "rfc1918").expect("result");
    let g = dg(&r);
    assert_eq!(g.value_type, "ip");
    let tcl = data_group_tcl(g);
    assert!(tcl.contains("type ip"));
    assert!(tcl.contains("10.0.0.0/8"));
}

#[test]
fn if_chain_ipv6_addresses() {
    crate::install_surfaces();
    let source = "if {$addr eq \"2001:db8::/32\"} {\n    drop\n} elseif {$addr eq \"fd00::/8\"} {\n    drop\n} elseif {$addr eq \"fe80::1\"} {\n    drop\n}";
    let r = if_dg(source, "blocked_v6").expect("result");
    let g = dg(&r);
    assert_eq!(g.value_type, "ip");
    let tcl = data_group_tcl(g);
    assert!(tcl.contains("2001:db8::/32"));
    assert!(tcl.contains("fd00::/8"));
    assert!(tcl.contains("fe80::1"));
}

#[test]
fn if_chain_integers_membership() {
    crate::install_surfaces();
    let source = "if {$port eq \"80\"} {\n    log local0. \"http\"\n} elseif {$port eq \"443\"} {\n    log local0. \"http\"\n} elseif {$port eq \"8080\"} {\n    log local0. \"http\"\n}";
    let r = if_dg(source, "http_ports").expect("result");
    assert_eq!(dg(&r).value_type, "integer");
}

#[test]
fn if_chain_value_mapping() {
    crate::install_surfaces();
    let source = "if {$port eq \"80\"} {\n    set proto http\n} elseif {$port eq \"443\"} {\n    set proto https\n} elseif {$port eq \"8080\"} {\n    set proto http\n}";
    let r = if_dg(source, "port_map").expect("result");
    assert_eq!(dg(&r).value_type, "string");
}

#[test]
fn switch_membership() {
    crate::install_surfaces();
    let source = "switch -exact -- $ext {\n    .jpg { set type image }\n    .png { set type image }\n    .gif { set type image }\n    .svg { set type image }\n}";
    let r = switch_dg(source, "image_types").expect("result");
    let g = dg(&r);
    assert_eq!(g.value_type, "string");
    assert_eq!(g.records.len(), 4);
}

#[test]
fn switch_value_mapping() {
    crate::install_surfaces();
    let source = "switch -exact -- $method {\n    GET { set handler handle_get }\n    POST { set handler handle_post }\n    PUT { set handler handle_put }\n    DELETE { set handler handle_delete }\n}";
    let r = switch_dg(source, "method_handler_map").expect("result");
    assert!(dg(&r).records.iter().any(|(_, v)| !v.is_empty()));
}

#[test]
fn or_chain_detection() {
    crate::install_surfaces();
    let source = "if {$host eq \"a.com\" || $host eq \"b.com\" || $host eq \"c.com\"} {\n    pool web_pool\n}";
    let r = if_dg(source, "allowed").expect("result");
    assert_eq!(dg(&r).records.len(), 3);
}

#[test]
fn too_few_values_returns_none() {
    crate::install_surfaces();
    assert!(if_dg("if {$x eq \"a\"} { puts ok }", "").is_none());
}

#[test]
fn unified_dispatch_tries_switch() {
    crate::install_surfaces();
    let source = "switch -exact -- $uri {\n    /api { set pool api_pool }\n    /web { set pool web_pool }\n    /cdn { set pool cdn_pool }\n}";
    let r = reg();
    let li = LineIndex::new(source);
    assert!(extract_to_datagroup(source, 0, "uri_pool", r.facts(), &li, config()).is_some());
}

#[test]
fn data_group_tcl_rendering() {
    crate::install_surfaces();
    let source = "if {$host eq \"a.com\"} {\n    pool web_pool\n} elseif {$host eq \"b.com\"} {\n    pool web_pool\n}";
    let r = if_dg(source, "hosts").expect("result");
    let tcl = data_group_tcl(dg(&r));
    assert!(tcl.contains("ltm data-group internal hosts"));
    assert!(tcl.contains("records"));
    assert!(tcl.contains("a.com"));
    assert!(tcl.contains("b.com"));
}

#[test]
fn if_rewrite_covers_entire_command() {
    crate::install_surfaces();
    let source = "if {$host eq \"a.com\"} {\n    pool web_pool\n} elseif {$host eq \"b.com\"} {\n    pool web_pool\n}";
    let r = if_dg(source, "hosts").expect("result");
    let applied = r.try_apply(source).unwrap();
    // Verify the full applied output (apply + tmsh).
    assert_eq!(
        applied,
        "if { [class match $host equals hosts] } {\n    pool web_pool\n}"
    );
    assert_eq!(
        data_group_tcl(dg(&r)),
        "ltm data-group internal hosts {\n    records {\n        a.com { }\n        b.com { }\n    }\n    type string\n}"
    );
    let trimmed = applied.trim();
    assert!(trimmed.ends_with('}'));
    assert!(!trimmed.ends_with("}}"), "{trimmed:?}");
}

#[test]
fn inside_when_body() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {\n    if {$host eq \"a.com\"} {\n        pool web_pool\n    } elseif {$host eq \"b.com\"} {\n        pool web_pool\n    } elseif {$host eq \"c.com\"} {\n        pool web_pool\n    }\n}";
    let r = reg();
    let li = LineIndex::new(source);
    let cursor = u32::try_from(source.find("if {").unwrap()).unwrap();
    let res =
        extract_to_datagroup(source, cursor, "", r.facts(), &li, config()).expect("nested result");
    let g = dg(&res);
    assert_eq!(g.value_type, "string");
    assert_eq!(g.records.len(), 3);
}

#[test]
fn if_chain_then_keyword() {
    crate::install_surfaces();
    let source = "if {$host eq \"a.com\"} then {\n    pool web_pool\n} elseif {$host eq \"b.com\"} then {\n    pool web_pool\n} elseif {$host eq \"c.com\"} then {\n    pool web_pool\n}";
    let r = if_dg(source, "allowed_hosts").expect("result");
    let g = dg(&r);
    assert_eq!(g.value_type, "string");
    assert_eq!(g.records.len(), 3);
    assert!(g.records.contains(&("b.com".to_owned(), String::new())));
    let applied = r.try_apply(source).unwrap();
    assert_eq!(
        applied,
        "if { [class match $host equals allowed_hosts] } {\n    pool web_pool\n}"
    );
}

#[test]
fn if_chain_then_keyword_with_else() {
    crate::install_surfaces();
    let source = "if {$host eq \"a.com\"} then {\n    pool a_pool\n} elseif {$host eq \"b.com\"} {\n    pool a_pool\n} else {\n    pool default_pool\n}";
    let r = if_dg(source, "hosts").expect("result");
    let g = dg(&r);
    assert_eq!(g.records.len(), 2);
    let applied = r.try_apply(source).unwrap();
    assert!(applied.contains("pool a_pool"), "{applied:?}");
    assert!(applied.contains("pool default_pool"), "{applied:?}");
    assert!(!applied.contains("then"), "{applied:?}");
}

#[test]
fn or_chain_then_keyword() {
    crate::install_surfaces();
    let source = "if {$host eq \"a.com\" || $host eq \"b.com\" || $host eq \"c.com\"} then {\n    pool web_pool\n}";
    let r = if_dg(source, "allowed").expect("result");
    assert_eq!(dg(&r).records.len(), 3);
    let applied = r.try_apply(source).unwrap();
    assert_eq!(
        applied,
        "if { [class match $host equals allowed] } {\n    pool web_pool\n}"
    );
}
