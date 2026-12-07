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

use tcl_bigip::links::*;

#[test]
fn irule_body_pool_ref_emits_resolved_link() {
    crate::install();
    let source = "ltm pool /Common/web_pool { }\nltm rule /Common/r {\nwhen HTTP_REQUEST { pool /Common/web_pool }\n}\n";
    let links = document_links(source);
    assert!(!links.is_empty(), "expected an iRule pool-ref link");
    let link = links
        .iter()
        .find(|l| l.tooltip.contains("/Common/web_pool"))
        .expect("pool ref link");
    // Resolves to the pool stanza on line 0.
    assert_eq!(link.target_line, Some(0), "{link:?}");
    assert_eq!(link.tooltip, "Go to /Common/web_pool");
}

#[test]
fn irule_body_unresolved_ref_emits_link_without_target() {
    crate::install();
    let source = "ltm rule /Common/r {\nwhen HTTP_REQUEST { pool /Common/missing }\n}\n";
    let links = document_links(source);
    assert_ne!(links, [] as [tcl_bigip::links::BigipLink; 0]);
    let link = links
        .iter()
        .find(|l| l.tooltip.contains("/Common/missing"))
        .expect("missing ref link");
    assert_eq!(link.target_line, None, "{link:?}");
    assert!(
        link.tooltip.contains("no definition found"),
        "{}",
        link.tooltip,
    );
}

#[test]
fn irule_links_follow_reached_helpers_but_not_dormant_procedures() {
    crate::install();
    let source = concat!(
        "ltm pool /Common/helper_pool { }\n",
        "ltm pool /Common/dormant_pool { }\n",
        "ltm rule /Common/r {\n",
        "proc helper {} { pool /Common/helper_pool }\n",
        "proc dormant {} { pool /Common/dormant_pool }\n",
        "when HTTP_REQUEST { call helper; dormant }\n",
        "}\n",
    );
    let links = document_links(source);
    assert!(
        links
            .iter()
            .any(|link| link.tooltip == "Go to /Common/helper_pool"),
        "reached helper reference must participate in BIG-IP links: {links:?}"
    );
    assert!(
        !links
            .iter()
            .any(|link| link.tooltip == "Go to /Common/dormant_pool"),
        "dormant procedure data must not create a graph edge: {links:?}"
    );
}

#[test]
fn property_value_emits_bounded_link_to_target() {
    crate::install();
    let source = "ltm monitor http /Common/http_probe { }\nltm pool /Common/web_pool {\n    monitor /Common/http_probe\n}\n";
    let links = document_links(source);
    let link = links
        .iter()
        .find(|l| l.tooltip == "Go to /Common/http_probe")
        .expect("monitor property link");
    // Resolves to the monitor stanza on line 0.
    assert_eq!(link.target_line, Some(0), "{link:?}");
    // The link range is the exact path token — bounded, not the whole
    // line, and (inclusive end) spans exactly the path length minus one.
    assert!(link.range.start.character > 0, "{link:?}");
    let span = link.range.end.character - link.range.start.character + 1;
    assert_eq!(
        span as usize,
        "/Common/http_probe".len(),
        "link range should cover exactly the path token: {link:?}",
    );
    // The reference sits on line 2 (the `monitor …` property line).
    assert_eq!(link.range.start.line, 2, "{link:?}");
}

#[test]
fn monitor_links_keep_family_and_generic_gtm_pool_selection() {
    crate::install();
    let source = "gtm monitor http /Common/probe { }
ltm monitor http /Common/probe { }
gtm pool /Common/generic {
    monitor probe
}
gtm pool a /Common/concrete {
    monitor probe
}
gtm server /Common/server {
    monitor probe
}
ltm node /Common/node {
    monitor probe
}
ltm pool /Common/pool {
    monitor probe
}
ltm pool /Common/nested {
    members {
        /Common/node:80 {
            monitor probe
        }
    }
}
";
    let resolved: Vec<_> = document_links(source)
        .iter()
        .filter(|link| link.tooltip == "Go to probe")
        .map(|link| (link.range.start.line, link.target_line))
        .collect();
    assert_eq!(
        resolved,
        [(3, Some(0)), (9, Some(0)), (12, Some(1)), (15, Some(1))]
    );
}

#[test]
fn compound_links_keep_historical_ssl_and_firewall_selectors() {
    crate::install();
    let source = "sys file ssl-cert /Common/leaf.crt { }
security firewall rule-list /Common/target_list { }
ltm profile server-ssl /Common/server {
    cert-key-chain { entry { cert /Common/leaf.crt } }
}
ltm profile http /Common/http {
    cert-key-chain { entry { cert /Common/leaf.crt } }
}
security firewall rule-list /Common/included {
    rules { entry { rule-list /Common/target_list } }
}
security firewall policy /Common/excluded {
    rules { entry { rule-list /Common/target_list } }
}
";
    let resolved: Vec<_> = document_links(source)
        .into_iter()
        .filter(|link| {
            matches!(
                link.tooltip.as_str(),
                "Go to /Common/leaf.crt" | "Go to /Common/target_list"
            )
        })
        .map(|link| (link.range.start.line, link.target_line))
        .collect();
    assert_eq!(resolved, [(3, Some(0)), (9, Some(1))]);
}

#[test]
fn firewall_endpoint_links_keep_last_blocks_and_reference_fields() {
    crate::install();
    let source = "security firewall port-list /Common/unused { }
security firewall port-list /Common/p1 { }
security firewall port-list /Common/p2 { }
security firewall address-list /Common/src { }
security firewall address-list /Common/dst { }
security firewall rule-list /Common/shared { }
security firewall rule-list /Common/example {
    rules { entry {
        source { port-lists { /Common/unused } }
        source {
            ports { /Common/unused }
            port-lists { /Common/p1 }
            port-lists { /Common/p2 }
            address-lists { /Common/src }
            Port-Lists { /Common/unused }
        }
        destination { address-lists { /Common/dst } }
        rule-list /Common/shared
    } }
}
";
    let links = document_links(source);
    let resolved: Vec<_> = links
        .iter()
        .map(|link| {
            (
                link.tooltip.as_str(),
                link.range.start.line,
                link.target_line,
            )
        })
        .collect();
    assert_eq!(
        resolved,
        [
            ("Go to /Common/p1", 11, Some(1)),
            ("Go to /Common/p2", 12, Some(2)),
            ("Go to /Common/src", 13, Some(3)),
            ("Go to /Common/dst", 16, Some(4)),
            ("Go to /Common/shared", 17, Some(5)),
        ]
    );
}

#[test]
fn certificate_links_keep_last_exact_field_and_file_kind() {
    crate::install();
    let source = "sys file ssl-cert /Common/leaf.crt { }
sys file ssl-cert /Common/old.crt { }
sys file ssl-key /Common/leaf.key { }
sys file ssl-cert /Common/chain.crt { }
ltm profile client-ssl /Common/profile {
    cert-key-chain { entry {
        cert /Common/old.crt
        cert /Common/leaf.crt
        key /Common/leaf.key
        chain /Common/chain.crt
        Chain /Common/old.crt
    } }
}
";
    let resolved: Vec<_> = document_links(source)
        .into_iter()
        .filter_map(|link| link.target_line)
        .collect();
    assert_eq!(resolved, [0, 2, 3]);
}

#[test]
fn snat_translation_links_only_the_selected_snat_pool() {
    crate::install();
    let source = concat!(
        "ltm pool /Common/shared { }\n",
        "ltm snatpool /Common/shared { }\n",
        "ltm snatpool /Common/unused { }\n",
        "ltm virtual /Common/translated {\n",
        "    source-address-translation {\n",
        "        pool /Common/unused\n",
        "        type snat\n",
        "        pool /Common/shared\n",
        "    }\n",
        "}\n",
        "ltm virtual /Common/automatic {\n",
        "    source-address-translation { type automap pool /Common/shared }\n",
        "}\n",
        "ltm virtual /Common/invalid {\n",
        "    source-address-translation { type bogus pool /Common/shared }\n",
        "}\n",
        "ltm virtual /Common/missing {\n",
        "    source-address-translation { type snat }\n",
        "}\n",
    );
    let links = document_links(source);
    let locations: Vec<_> = links
        .iter()
        .map(|link| {
            (
                link.range.start.line,
                link.range.start.character,
                link.range.end.character,
                link.target_line,
                link.tooltip.as_str(),
            )
        })
        .collect();
    assert_eq!(locations, [(7, 13, 26, Some(1), "Go to /Common/shared")]);
}

#[test]
fn flat_rule_list_links_each_resolved_occurrence_in_order() {
    crate::install();
    let source = concat!(
        "ltm rule /Common/r {\n    when HTTP_REQUEST { }\n}\n",
        "ltm virtual /Common/v {\n",
        "    rules { /Common/r /Common/r /Common/missing }\n",
        "    Rules { /Common/r }\n",
        "}\n",
    );
    let links = document_links(source);
    let locations: Vec<_> = links
        .iter()
        .map(|link| {
            (
                link.range.start.line,
                link.range.start.character,
                link.range.end.character,
                link.target_line,
                link.tooltip.as_str(),
            )
        })
        .collect();
    assert_eq!(
        locations,
        [
            (4, 12, 20, Some(0), "Go to /Common/r"),
            (4, 22, 30, Some(0), "Go to /Common/r"),
        ],
    );
}

#[test]
fn keyed_block_profiles_emit_per_item_links() {
    crate::install();
    let source = "ltm virtual /Common/v {\n    profiles {\n        /Common/clientssl { context clientside }\n        /Common/http { }\n    }\n}\nltm profile client-ssl /Common/clientssl { }\nltm profile http /Common/http { }\n";
    let links = document_links(source);
    let tooltips: Vec<&str> = links.iter().map(|l| l.tooltip.as_str()).collect();
    assert!(
        tooltips.contains(&"Go to /Common/clientssl"),
        "{tooltips:?}",
    );
    assert!(tooltips.contains(&"Go to /Common/http"), "{tooltips:?}");
}

#[test]
fn no_irule_no_property_refs_yields_no_links() {
    crate::install();
    // A lone pool with no references contributes nothing.
    assert_eq!(
        document_links("ltm pool /Common/p { }\n"),
        [] as [tcl_bigip::links::BigipLink; 0]
    );
}

#[test]
fn empty_source_is_safe() {
    crate::install();
    assert_eq!(document_links(""), [] as [tcl_bigip::links::BigipLink; 0]);
    assert_eq!(
        document_links("   \n  "),
        [] as [tcl_bigip::links::BigipLink; 0]
    );
}
