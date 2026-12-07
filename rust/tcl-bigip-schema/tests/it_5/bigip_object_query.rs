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

//! Differential tests for the BIG-IP object-registry query layer.
//!
//! Asserts `kind_for_header` / `candidate_kinds_for_key` /
//! `candidate_kinds_for_section_item` reproduce the registry resolution exactly,
//! over a captured golden registry (every header in the registry, plus every
//! property name per container, probed across several sections).
//! Self-contained — no external reference process at test time.
//!
//! `kind_for_header` (the structural header→kind map), `candidate_kinds_for_key`,
//! and `candidate_kinds_for_section_item` must all match the golden **exactly** —
//! every probe, no exceptions. The registry **data** (`bigip/data`) is
//! generated, so there is no data drift to pin.

use std::collections::BTreeSet;

use tcl_bigip_schema::{
    GraphReferenceList, REFERENCE_EDGES, ReferenceEdge, default_registry, reference_edges_from,
    reference_targets,
};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("read fixture")
}

#[test]
fn object_query_matches_golden() {
    let reg = default_registry();
    let mut checked = 0usize;
    let mut header_mismatches: Vec<String> = Vec::new();
    let mut candidate_mismatches: BTreeSet<String> = BTreeSet::new();

    for line in fixture("object_query.golden.tsv").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "H" => {
                let (module, object_type, want) = (f[1], f[2], f[3]);
                let got = reg.kind_for_header(module, object_type).unwrap_or("-");
                if got != want {
                    header_mismatches.push(format!(
                        "kind_for_header({module:?},{object_type:?}): got {got:?} want {want:?}"
                    ));
                }
            }
            "K" => {
                let (module, object_type, name) = (f[1], f[2], f[3]);
                let section = if f[4] == "<none>" { None } else { Some(f[4]) };
                let want: Vec<&str> = f[5].split(',').collect();
                let got =
                    reg.candidate_kinds_for_key(name, section, Some(module), Some(object_type));
                if got != want {
                    candidate_mismatches.insert(format!(
                        "  candidate_kinds_for_key({name:?},sec={section:?},{module}/{object_type})"
                    ));
                }
            }
            "S" => {
                let (module, object_type, name) = (f[1], f[2], f[3]);
                let want: Vec<&str> = f[4].split(',').collect();
                let got =
                    reg.candidate_kinds_for_section_item(name, Some(module), Some(object_type));
                if got != want {
                    candidate_mismatches.insert(format!(
                        "  candidate_kinds_for_section_item({name:?},{module}/{object_type})"
                    ));
                }
            }
            other => panic!("unknown golden row tag {other:?}"),
        }
        checked += 1;
    }
    assert!(checked > 3000, "golden unexpectedly small: {checked} rows");

    // The structural header→kind mapping must be exactly in sync.
    assert!(
        header_mismatches.is_empty(),
        "kind_for_header diverged from the reference:\n{}",
        header_mismatches.join("\n")
    );

    // candidate_kinds_* must match the golden on every probe.
    assert!(
        candidate_mismatches.is_empty(),
        "candidate_kinds diverged from the reference ({} rows):\n{}",
        candidate_mismatches.len(),
        candidate_mismatches
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn monitor_defaults_from_edges_match_every_authored_monitor() {
    let registry = default_registry();
    let mut expected = Vec::new();
    for spec in registry.specs() {
        if spec.header_types.iter().any(|&(module, object_type)| {
            matches!(module, "gtm" | "ltm") && object_type.starts_with("monitor ")
        }) {
            for property in spec
                .properties
                .iter()
                .filter(|property| property.name == "defaults-from")
            {
                expected.push(ReferenceEdge {
                    from_kind: spec.kind(),
                    property: property.name,
                    section: None,
                    to_kinds: property.references,
                });
            }
        }
    }
    expected.sort_unstable_by_key(|edge| edge.from_kind);
    assert_ne!(expected, [] as [ReferenceEdge; 0]);
    let actual: Vec<_> = REFERENCE_EDGES
        .iter()
        .filter(|edge| {
            (edge.from_kind.starts_with("ltm_monitor_")
                || edge.from_kind.starts_with("gtm_monitor_"))
                && edge.property == "defaults-from"
        })
        .copied()
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn persistence_defaults_from_targets_match_the_authored_profiles() {
    let registry = default_registry();
    for spec in registry.specs() {
        let Some(&(module, object_type)) =
            spec.header_types.iter().find(|&&(module, object_type)| {
                module == "ltm" && object_type.starts_with("persistence ")
            })
        else {
            continue;
        };
        let expected = registry
            .property(module, object_type, &["defaults-from"])
            .map_or(&[][..], |property| property.references);
        assert_eq!(
            reference_targets(spec.kind(), "defaults-from"),
            expected,
            "{object_type}"
        );
    }
    assert_eq!(
        reference_targets("ltm_persistence_cookie", "defaults-from"),
        ["ltm_persistence_cookie"]
    );
}

#[test]
fn wideip_pool_edges_match_every_authored_record_type() {
    let registry = default_registry();
    let mut expected = Vec::new();
    for spec in registry.specs() {
        let Some(&(module, object_type)) = spec
            .header_types
            .iter()
            .find(|&&(module, object_type)| module == "gtm" && object_type.starts_with("wideip "))
        else {
            continue;
        };
        for name in ["last-resort-pool", "pools"] {
            let property = registry
                .property(module, object_type, &[name])
                .expect("Wide IP pool property");
            expected.push(ReferenceEdge {
                from_kind: spec.kind(),
                property: name,
                section: None,
                to_kinds: property.references,
            });
        }
    }
    expected.sort_unstable_by_key(|edge| (edge.from_kind, edge.property));
    assert_ne!(expected, [] as [ReferenceEdge; 0]);
    let actual: Vec<_> = REFERENCE_EDGES
        .iter()
        .filter(|edge| {
            edge.from_kind.starts_with("gtm_wideip_")
                && matches!(edge.property, "last-resort-pool" | "pools")
        })
        .copied()
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn profile_inheritance_preserves_the_public_compatibility_scope() {
    let registry = default_registry();
    for spec in registry.specs() {
        let Some(&(module, object_type)) =
            spec.header_types.iter().find(|&&(module, object_type)| {
                matches!(module, "api-protection" | "apm" | "ltm" | "pem" | "wom")
                    && object_type.starts_with("profile ")
            })
        else {
            continue;
        };
        let declared = registry
            .property(module, object_type, &["defaults-from"])
            .map_or(&[][..], |property| property.references);
        let published = reference_targets(spec.kind(), "defaults-from");
        if module == "ltm" && matches!(object_type, "profile httprouter" | "profile mapt") {
            assert_eq!(declared, [spec.kind()]);
            assert!(published.is_empty(), "{object_type}");
        } else {
            assert_eq!(published, declared, "{object_type}");
        }
    }
}

#[test]
fn api_protection_and_oauth_default_profiles_keep_their_create_edges() {
    for kind in ["api_protection_profile_apiprotection", "apm_profile_oauth"] {
        let edges: Vec<_> = REFERENCE_EDGES
            .iter()
            .filter(|edge| edge.from_kind == kind && edge.property == "defaults-from")
            .map(|edge| (edge.section, edge.to_kinds))
            .collect();
        let targets = [kind];
        assert_eq!(
            edges,
            [(None, &targets[..]), (Some("create"), &targets[..])]
        );
        assert_eq!(reference_targets(kind, "defaults-from"), targets);
    }
}

#[test]
fn analytics_device_groups_preserve_the_public_compatibility_scope() {
    let registry = default_registry();
    for spec in registry.specs() {
        let Some(&(module, object_type)) =
            spec.header_types.iter().find(|&&(module, object_type)| {
                module == "analytics" && object_type.ends_with(" scheduled-report")
            })
        else {
            continue;
        };
        let declared = registry
            .property(module, object_type, &["device-group"])
            .expect("scheduled report with a device-group property")
            .references;
        assert_eq!(declared, ["cm_device_group"], "{object_type}");
        let published = reference_targets(spec.kind(), "device-group");
        if object_type == "dos-l3 scheduled-report" {
            assert!(published.is_empty(), "{object_type}");
        } else {
            assert_eq!(published, declared, "{object_type}");
        }
    }
}

#[test]
fn gtm_listener_rule_edges_follow_the_authored_rule_kind() {
    let registry = default_registry();
    for object_type in ["listener", "listener-doh-proxy", "listener-doh-server"] {
        let kind = registry
            .kind_for_header("gtm", object_type)
            .expect("GTM listener kind");
        let property = registry
            .property("gtm", object_type, &["rules"])
            .expect("GTM listener rules property");
        assert_eq!(property.references, ["gtm_rule"], "{object_type}");
        assert_eq!(reference_targets(kind, "rules"), property.references);
    }
}

#[test]
fn route_domain_edges_keep_the_historical_compatibility_scope() {
    let registry = default_registry();
    for spec in registry.specs() {
        for &(module, object_type) in spec.header_types {
            let Some(property) = registry.property(module, object_type, &["route-domain"]) else {
                continue;
            };
            if !property.in_sections.is_empty() || property.references != ["net_route_domain"] {
                continue;
            }
            let published = reference_targets(spec.kind(), "route-domain");
            if module == "net" && object_type.starts_with("routing ") {
                assert!(published.is_empty(), "{object_type}");
            } else {
                assert_eq!(published, property.references, "{object_type}");
            }
        }
    }

    assert_eq!(
        reference_targets("security_ip_intelligence_info", "route-domain"),
        ["net_route_domain"]
    );
    let nested: Vec<_> = REFERENCE_EDGES
        .iter()
        .filter(|edge| edge.property == "route-domain")
        .filter_map(|edge| {
            edge.section
                .map(|section| (edge.from_kind, section, edge.to_kinds))
        })
        .collect();
    assert_eq!(
        nested,
        [
            (
                "ltm_profile_http",
                "explicit-proxy",
                &["net_route_domain"][..]
            ),
            (
                "security_scrubber_profile",
                "scrubber-rt-domain",
                &["net_route_domain"][..]
            )
        ]
    );
    for (kind, _, targets) in nested {
        assert_eq!(reference_targets(kind, "route-domain"), targets);
    }
}

#[test]
fn snat_pool_edges_keep_declared_and_historical_targets() {
    let registry = default_registry();
    for object_type in ["snat", "virtual"] {
        let kind = registry
            .kind_for_header("ltm", object_type)
            .expect("LTM translation kind");
        let property = registry
            .property("ltm", object_type, &["snatpool"])
            .expect("LTM snatpool property");
        assert_eq!(property.references, ["ltm_snatpool"], "{object_type}");
        assert_eq!(reference_targets(kind, "snatpool"), property.references);
    }
    for kind in ["apm_policy_agent_route_domain_selection", "ltm_policy"] {
        assert_eq!(reference_targets(kind, "snatpool"), ["ltm_snatpool"]);
    }
}

#[test]
fn traffic_group_edges_keep_declared_and_historical_targets() {
    let registry = default_registry();
    let mut expected = BTreeSet::from(["security_blacklist_publisher_profile", "sys_failover"]);
    expected.extend(
        registry
            .specs()
            .iter()
            .copied()
            .filter(|spec| {
                spec.properties.iter().any(|property| {
                    property.name == "traffic-group"
                        && property.in_sections.is_empty()
                        && property.references == ["cm_traffic_group"]
                })
            })
            .map(tcl_bigip_schema::BigipObjectSpec::kind),
    );
    let actual: Vec<_> = REFERENCE_EDGES
        .iter()
        .filter(|edge| edge.property == "traffic-group")
        .map(|edge| (edge.from_kind, edge.section, edge.to_kinds))
        .collect();
    let expected: Vec<_> = expected
        .into_iter()
        .map(|kind| (kind, None, &["cm_traffic_group"][..]))
        .collect();
    assert_eq!(actual, expected);
    assert_eq!(
        reference_targets("security_blacklist_publisher_profile", "traffic-group"),
        ["cm_traffic_group"]
    );
    assert_eq!(
        reference_targets("sys_failover", "traffic-group"),
        ["cm_traffic_group"]
    );
}

#[test]
fn virtual_server_links_keep_top_level_and_translation_targets_distinct() {
    let registry = default_registry();
    for (name, targets) in [
        ("destination", &["ltm_virtual_address"][..]),
        ("last-hop-pool", &["ltm_pool"][..]),
        ("pool", &["ltm_pool"][..]),
    ] {
        let property = registry
            .property("ltm", "virtual", &[name])
            .expect("virtual-server property");
        assert_eq!(property.references, targets, "{name}");
        assert_eq!(reference_targets("ltm_virtual", name), targets, "{name}");
    }

    let pool_edges: Vec<_> = REFERENCE_EDGES
        .iter()
        .filter(|edge| edge.from_kind == "ltm_virtual" && edge.property == "pool")
        .map(|edge| (edge.section, edge.to_kinds))
        .collect();
    assert_eq!(
        pool_edges,
        [
            (None, &["ltm_pool"][..]),
            (
                Some("source-address-translation"),
                &["ltm_snatpool", "ltm_lsn_pool"][..]
            ),
        ]
    );
}

#[test]
fn object_property_edges_follow_the_authored_target_kind() {
    let registry = default_registry();
    for (module, object_type, name, target) in [
        ("auth", "user", "partition-access", "auth_partition"),
        ("cm", "traffic-group", "ha-order", "cm_device"),
        ("ltm", "pool", "members", "ltm_node"),
        ("wam", "application", "policy", "wam_policy"),
    ] {
        let kind = registry
            .kind_for_header(module, object_type)
            .expect("BIG-IP source kind");
        let property = registry
            .property(module, object_type, &[name])
            .expect("BIG-IP reference property");
        assert_eq!(property.references, [target], "{kind}/{name}");
        assert_eq!(reference_targets(kind, name), property.references);
        let edges: Vec<_> = REFERENCE_EDGES
            .iter()
            .filter(|edge| edge.from_kind == kind && edge.property == name)
            .map(|edge| (edge.section, edge.to_kinds))
            .collect();
        assert_eq!(edges, [(None, property.references)]);
    }
}

#[test]
fn virtual_server_lists_follow_graph_targets_without_reordering_metadata() {
    let registry = default_registry();
    for property in ["persist", "policies", "rules", "vlans"] {
        let display = match registry
            .graph_reference_list("ltm", "virtual", property)
            .expect("virtual-server graph list")
        {
            GraphReferenceList::Words(display) | GraphReferenceList::Keys(display) => display,
        };
        let targets = registry.candidate_registry_kinds_for_display(display);
        assert!(!targets.is_empty(), "{property}");
        assert_eq!(
            reference_targets("ltm_virtual", property),
            targets.as_slice(),
            "{property}"
        );
    }

    assert_eq!(reference_targets("ltm_virtual", "policies"), ["ltm_policy"]);
    assert_eq!(reference_targets("ltm_virtual", "rules"), ["ltm_rule"]);
    assert_eq!(reference_targets("ltm_virtual", "vlans"), ["net_vlan"]);
    let persist = reference_targets("ltm_virtual", "persist");
    assert_eq!(persist.len(), 11);
    let edges: Vec<_> = reference_edges_from("ltm_virtual")
        .filter(|edge| edge.property == "persist")
        .map(|edge| (edge.section, edge.to_kinds))
        .collect();
    assert_eq!(edges, [(None, persist), (Some("metadata"), persist)]);
}

#[test]
fn reference_targets_uses_the_first_matching_section() {
    assert_eq!(reference_targets("ltm_virtual", "pool"), ["ltm_pool"]);
    assert_eq!(
        reference_targets("security_log_profile", "field-list"),
        ["net_route_domain"]
    );
}
