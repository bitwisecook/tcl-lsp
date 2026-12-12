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

use std::fs;

use flate2::{Compression, write::GzEncoder};
use serde_json::json;
use tcl_bigip_io::{PassphraseOptions, ucs::config_members};
use tcl_bigip_rest::{
    archive::{ArchiveDriver, Format},
    lifecycle::{Kind, ObjectId, Observation},
};

const RULE: &str = "ltm rule test {
    when HTTP_REQUEST { log local0. test }
}
";
const VIRTUAL: &str = "ltm virtual /Tenant/checkout {
    destination /Tenant/192.0.2.1:443
    rules { /Tenant/test /Common/second }
}
";

fn tar_gzip(members: &[(&str, &str)]) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    for (path, source) in members {
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o600);
        header.set_size(source.len() as u64);
        header.set_cksum();
        tar.append_data(&mut header, path, source.as_bytes())
            .unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

fn id(kind: Kind, partition: &str, name: &str) -> ObjectId {
    ObjectId {
        authority: "east".into(),
        partition: partition.into(),
        kind,
        name: format!("/{partition}/{name}"),
    }
}

fn check_archive(format: Format, bytes: &[u8], partition: &str) {
    let file =
        std::env::temp_dir().join(format!("tcl-lsp-archive-{format:?}-{}", std::process::id()));
    fs::write(&file, bytes).unwrap();
    let driver = ArchiveDriver::open(&file, format, &PassphraseOptions::default());
    fs::remove_file(&file).unwrap();
    let driver = driver.unwrap();
    let rule = id(Kind::Rule, partition, "test");
    let reading = driver.observe(&rule, &json!({"apiAnonymous": ""}));
    assert!(
        matches!(reading, Observation::Present { value, restorable: false, owner: None, .. }
        if value["apiAnonymous"].as_str().unwrap().contains("HTTP_REQUEST"))
    );
    assert!(
        driver
            .inventory()
            .any(|(kind, path)| kind == rule.kind && path == rule.name)
    );
    assert_eq!(
        driver.observe(&rule, &json!({"unrecorded": true})),
        Observation::Unknown
    );
    assert_eq!(
        driver.observe(
            &id(Kind::Rule, partition, "missing"),
            &json!({"apiAnonymous": ""})
        ),
        Observation::Unknown
    );
    let virtual_server = id(Kind::Virtual, "Tenant", "checkout");
    assert!(
        matches!(driver.observe(&virtual_server, &json!({"rules": []})),
        Observation::Present { value, .. } if value["rules"] == json!(["/Tenant/test", "/Common/second"]))
    );
}

#[test]
fn scf_config_is_read_only() {
    check_archive(Format::Scf, format!("{RULE}{VIRTUAL}").as_bytes(), "Common");
}

#[test]
fn ucs_and_qkview_read_partition_config() {
    let bytes = tar_gzip(&[
        (
            "config/partitions/Tenant/bigip.conf",
            &format!("{RULE}{VIRTUAL}"),
        ),
        ("var/log/ltm", "excluded"),
        ("config/ssl/ssl.key/private.key", "excluded"),
    ]);
    check_archive(Format::Ucs, &bytes, "Tenant");
    check_archive(Format::Qkview, &bytes, "Tenant");
    let members = config_members(&bytes, 4096, 65536).unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].partition, "Tenant");
}

#[test]
fn archive_reader_checks_layout_duplicates_and_size() {
    let unsupported = tar_gzip(&[("var/log/ltm", "partial diagnostic")]);
    assert!(config_members(&unsupported, 4096, 65536).is_err());
    let duplicate = tar_gzip(&[("config/bigip.conf", RULE), ("config/bigip.conf", VIRTUAL)]);
    assert!(config_members(&duplicate, 4096, 65536).is_err());
    let supported = tar_gzip(&[("config/bigip.conf", RULE)]);
    assert!(config_members(&supported, 2, 65536).is_err());
    assert!(config_members(&supported, 4096, 20).is_err());
}

#[test]
fn managed_archive_normalises_monitor_policy_and_irule_names() {
    use tcl_bigip_rest::managed::{MonitorPolicy, ReadDriver};

    let path = std::env::temp_dir().join(format!("managed-monitor-{}.scf", std::process::id()));
    fs::write(
        &path,
        format!(
            "{RULE}{VIRTUAL}ltm pool /Tenant/web {{
    monitor min 2 of {{ /Tenant/tcp /Tenant/App/http /Common/icmp }}
}}
"
        ),
    )
    .unwrap();
    let driver = ArchiveDriver::open(&path, Format::Scf, &PassphraseOptions::default());
    fs::remove_file(path).unwrap();
    let driver = driver.unwrap();
    let observe = |kind, partition, name, projection: &serde_json::Value| {
        ReadDriver::observe(&driver, "east", &id(kind, partition, name), projection).unwrap()
    };
    let monitor = json!({"mode":"at_least","minimum":2,
        "monitors":["/Tenant/tcp","/Tenant/App/http","/Common/icmp"]});
    assert!(matches!(
        observe(Kind::Pool, "Tenant", "web", &json!({"monitor_policy":null})),
        Observation::Present { value, .. } if value["monitor_policy"] == monitor
    ));
    assert!(matches!(
        observe(Kind::Virtual, "Tenant", "checkout", &json!({"rule_paths":[]})),
        Observation::Present { value, .. } if value["rule_paths"] == json!(["/Tenant/test", "/Common/second"])
    ));
    assert!(matches!(
        observe(Kind::Rule, "Common", "test", &json!({"source":""})),
        Observation::Present { value, .. } if value["source"].as_str().unwrap().contains("HTTP_REQUEST")
    ));
    for (syntax, mode) in [
        ("default", "inherit"),
        ("none", "disabled"),
        ("/Common/tcp", "all_of"),
        ("/Common/http and /Common/icmp", "all_of"),
    ] {
        assert_eq!(
            MonitorPolicy::parse(syntax).unwrap().projection()["mode"],
            mode
        );
    }
    let quorum =
        MonitorPolicy::parse("min 2 of { /Tenant/tcp /Tenant/App/http /Common/icmp }").unwrap();
    assert_eq!(quorum.projection(), monitor);
    assert_eq!(
        quorum.tmsh_expression().unwrap(),
        "min 2 of { /Tenant/tcp /Tenant/App/http /Common/icmp }"
    );
    for syntax in [
        "min 3 of { /Common/tcp }",
        "min 1 of { /Common/tcp } junk }",
        "tcp",
    ] {
        assert!(MonitorPolicy::parse(syntax).is_err());
    }
}
