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

use serde_json::json;
use tcl_bigip_rest::{
    api::{Api, Class, DeviceIdentity},
    appliance::Appliance,
    managed::{ReadShape, ReadValue},
    routes::{InspectMethod, PathError, RouteCatalog},
    transport::Delivery,
};

use super::{Script, Step, answered, local_device};

#[test]
fn the_catalog_covers_v21_and_keeps_each_profile_separate() {
    let catalog = RouteCatalog::v21();
    assert_eq!(catalog.profiles.len(), 4);
    assert_eq!(
        catalog
            .endpoints()
            .iter()
            .filter(|row| row.has_v21_evidence())
            .count(),
        1937
    );
    let identity = DeviceIdentity {
        member: "fixture".into(),
        version: "21.1.0.1".into(),
        build: "0.0.26".into(),
    };
    assert_eq!(catalog.profiles_for(&identity).count(), 4);
    let unknown = DeviceIdentity {
        build: "other".into(),
        ..identity
    };
    assert_eq!(catalog.profiles_for(&unknown).count(), 0);
    for endpoint in catalog.endpoints() {
        let parameters = endpoint
            .path()
            .split('/')
            .filter(|part| part.starts_with(['{', '<']))
            .map(|_| "fixture")
            .collect::<Vec<_>>();
        let bound = endpoint
            .bind(&parameters)
            .unwrap_or_else(|error| panic!("{}: {error}", endpoint.path()));
        assert!(!bound.as_str().contains(['{', '<']));
    }
    let gtm = catalog.endpoint("/mgmt/tm/gtm/wideip").unwrap();
    assert_eq!(gtm.captures["vm212-ha-seed"].options_status, Some(404));
    assert_eq!(
        gtm.captures["vm211-gtm-sync-only"].options_status,
        Some(200)
    );
}

#[test]
fn bind_keys_and_queries_without_changing_the_request_target() {
    let catalog = RouteCatalog::v21();
    let route = catalog
        .endpoint("/mgmt/tm/ltm/pool/{resource-id}/members/{member-id}")
        .unwrap();
    let path = route
        .bind(&["/Common/app/pool", "/Common/2001:db8::1%7.443"])
        .unwrap();
    assert_eq!(
        path.with_query(&[("$select", "fullPath,generation"), ("name", "a&b")])
            .as_str(),
        "/mgmt/tm/ltm/pool/~Common~app~pool/members/~Common~2001%3Adb8%3A%3A1%257.443?%24select=fullPath%2Cgeneration&name=a%26b"
    );
    assert_eq!(
        route.bind(&["/Common/pool"]),
        Err(PathError::ParameterCount)
    );
    assert_eq!(
        route.bind(&["/Common/../pool", "x"]),
        Err(PathError::InvalidParameter)
    );
    assert_eq!(
        route.bind(&["//elsewhere/pool", "x"]),
        Err(PathError::InvalidParameter)
    );
}

#[test]
fn the_driver_preserves_native_options_status() {
    let path = "/mgmt/tm/gtm/wideip";
    let script = Script::new([answered("OPTIONS", path, 404, &json!({"code": 404}))]);
    let endpoint = RouteCatalog::v21()
        .endpoint(path)
        .unwrap()
        .bind(&[])
        .unwrap();
    let response = Api::new(&script)
        .inspect_endpoint(&endpoint, InspectMethod::Options)
        .unwrap();
    assert_eq!(response.status(), 404);
    assert!(script.0.borrow().is_empty());
}

#[test]
fn the_adapter_paginates_and_stamps_a_collection() {
    let path = "/mgmt/tm/ltm/pool";
    let kind = "tm:ltm:pool:poolcollectionstate";
    let script = Script::new(
        local_device("east")
            .into_iter()
            .chain(local_device("east"))
            .chain([
                Step::json("GET", path, &json!({
                    "kind":kind,"startIndex":1,"itemsPerPage":1,"totalItems":2,
                    "items":[{"name":"first"}],"nextLink":"https://localhost/mgmt/tm/ltm/pool?$skip=1"
                })),
                Step::json("GET", "/mgmt/tm/ltm/pool?$skip=1", &json!({
                    "kind":kind,"startIndex":2,"itemsPerPage":1,"totalItems":2,
                    "items":[{"name":"second"}]
                })),
            ])
            .chain(local_device("east")),
    );
    let appliance = Appliance::connect(Api::new(&script)).unwrap();
    let endpoint = RouteCatalog::v21()
        .endpoint(path)
        .unwrap()
        .bind(&[])
        .unwrap();
    let result = appliance
        .read_endpoint(&endpoint, ReadShape::Collection { kind })
        .unwrap();
    assert_eq!(result.device.member, "machineId:east");
    assert!(matches!(result.value, ReadValue::Collection(result) if result.items.len() == 2));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn the_adapter_rejects_an_error_envelope_inside_http_success() {
    let path = "/mgmt/tm/sys/log/ltm/stats";
    let script = Script::new(
        local_device("east")
            .into_iter()
            .chain(local_device("east"))
            .chain([Step::json(
                "GET",
                path,
                &json!({
                    "code":400,"apiError":26_214_401,"message":"01070822:3: Access Denied"
                }),
            )]),
    );
    let appliance = Appliance::connect(Api::new(&script)).unwrap();
    let endpoint = RouteCatalog::v21()
        .endpoint(path)
        .unwrap()
        .bind(&[])
        .unwrap();
    let error = appliance
        .read_endpoint(
            &endpoint,
            ReadShape::Document {
                kind: "tm:sys:log:logstats",
            },
        )
        .unwrap_err();
    assert_eq!(error.delivery(), Some(Delivery::Answered));
    assert_eq!(error.class(), Some(Class::Unrecognised));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn the_adapter_discards_a_successful_read_after_a_peer_change() {
    let path = "/mgmt/tm/ltm/rule/~Common~example";
    let kind = "tm:ltm:rule:rulestate";
    let script = Script::new(
        local_device("east")
            .into_iter()
            .chain(local_device("east"))
            .chain([Step::json(
                "GET",
                path,
                &json!({"kind":kind,"fullPath":"/Common/example"}),
            )])
            .chain(local_device("west")),
    );
    let appliance = Appliance::connect(Api::new(&script)).unwrap();
    let endpoint = RouteCatalog::v21()
        .endpoint("/mgmt/tm/ltm/rule/{resource-id}")
        .unwrap()
        .bind(&["/Common/example"])
        .unwrap();
    let error = appliance
        .read_endpoint(
            &endpoint,
            ReadShape::Object {
                kind,
                full_path: "/Common/example",
                projected: false,
            },
        )
        .unwrap_err();
    assert!(matches!(
        error,
        tcl_bigip_rest::managed::ReadError::Rest(tcl_bigip_rest::appliance::Error::WrongDevice(_))
    ));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn the_adapter_reads_an_unpaged_collection_without_claiming_completeness() {
    let path = "/mgmt/tm/ltm/pool/~Common~example/members";
    let kind = "tm:ltm:pool:members:memberscollectionstate";
    let script = Script::new(
        local_device("east")
            .into_iter()
            .chain(local_device("east"))
            .chain([Step::json(
                "GET",
                path,
                &json!({"kind":kind,"items":[{"name":"member"}]}),
            )])
            .chain(local_device("east")),
    );
    let appliance = Appliance::connect(Api::new(&script)).unwrap();
    let endpoint = RouteCatalog::v21()
        .endpoint("/mgmt/tm/ltm/pool/{resource-id}/members")
        .unwrap()
        .bind(&["/Common/example"])
        .unwrap();
    let result = appliance
        .read_endpoint(&endpoint, ReadShape::CollectionPage { kind })
        .unwrap();
    assert!(
        matches!(result.value, ReadValue::Document(response) if response.body()["items"][0]["name"] == "member")
    );
    assert!(script.0.borrow().is_empty());
}

#[test]
fn the_pool_adapter_normalises_the_captured_monitor_forms() {
    let path = "/mgmt/tm/ltm/pool/~Common~example";
    let native = |monitor: Option<&str>| {
        let mut value = json!({"kind":"tm:ltm:pool:poolstate","fullPath":"/Common/example"});
        if let Some(expression) = monitor {
            value["monitor"] = json!(expression);
        }
        Step::json("GET", path, &value)
    };
    let script = Script::new(
        local_device("east")
            .into_iter()
            .chain(local_device("east"))
            .chain([native(None)])
            .chain(local_device("east"))
            .chain(local_device("east"))
            .chain([native(Some("/Common/tcp and /Common/http"))])
            .chain(local_device("east")),
    );
    let appliance = Appliance::connect(Api::new(&script)).unwrap();
    let disabled = appliance
        .pool_monitor_policy("/Common/example")
        .unwrap()
        .unwrap();
    let all = appliance
        .pool_monitor_policy("/Common/example")
        .unwrap()
        .unwrap();
    assert_eq!(disabled.projection(), json!({"mode":"disabled"}));
    assert_eq!(
        all.projection(),
        json!({"mode":"all_of","monitors":["/Common/tcp", "/Common/http"]})
    );
    assert!(script.0.borrow().is_empty());
}
