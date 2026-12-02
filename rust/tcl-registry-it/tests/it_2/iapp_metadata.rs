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

use tcl_dialect::model::{Version, VersionAxisId, VersionSet, VersionSetError};
use tcl_lib_iapps::iapp_metadata::*;

fn version(text: &str) -> Version {
    Version::parse(text).expect("test version")
}

/// The declared interval is action-local evidence on the BIG-IP axis,
/// and it narrows the workspace targets rather than the other way
/// round (F7).
#[test]
fn a_template_range_narrows_the_configured_targets() {
    let overlay = parse_iapp_action_metadata([
        ("requires-bigip-version-min", "13.1.0"),
        ("requires-bigip-version-max", "17.1.0"),
        ("description", "ignored"),
    ])
    .expect("well-formed metadata");
    assert_eq!(overlay.declared_min.as_deref(), Some("13.1.0"));
    assert_eq!(overlay.declared_max.as_deref(), Some("17.1.0"));
    assert!(overlay.bigip_range.contains(&version("13.1.0")));
    assert!(overlay.bigip_range.contains(&version("15.1.5")));
    assert!(
        overlay.bigip_range.contains(&version("17.1.0")),
        "the declared maximum is admitted"
    );
    assert!(!overlay.bigip_range.contains(&version("12.1.0")));
    assert!(!overlay.bigip_range.contains(&version("21.1.0.1")));

    let workspace = VersionSet::from_requirements(VersionAxisId::big_ip(), &["15.0-"])
        .expect("workspace targets");
    let effective = overlay.effective_targets(&workspace).expect("same axis");
    assert!(effective.contains(&version("15.1.5")));
    assert!(
        !effective.contains(&version("13.1.0")),
        "outside the workspace targets"
    );
    assert!(
        !effective.contains(&version("21.1.0.1")),
        "outside the template's declared range"
    );
}

/// The axis is typed: a Tcl target set cannot be intersected with a
/// BIG-IP interval, however similar the numbers look (F6/I2).
#[test]
fn a_tcl_target_set_cannot_be_intersected_with_a_bigip_interval() {
    let overlay = parse_iapp_action_metadata([("requires-bigip-version-min", "13.1.0")])
        .expect("well-formed metadata");
    let tcl = VersionSet::from_requirements(
        VersionAxisId::core(tcl_dialect::model::family::Family::Tcl),
        &["8.5"],
    )
    .expect("core targets");
    assert!(matches!(
        overlay.effective_targets(&tcl),
        Err(VersionSetError::AxisMismatch { .. })
    ));
}

/// An omitted `run-as` means the calling user — an unknown principal,
/// which widens rather than inheriting an administrator surface.
#[test]
fn an_omitted_principal_widens_authorisation() {
    let omitted = parse_iapp_action_metadata([("role-acl", "{ admin manager }")])
        .expect("well-formed metadata");
    assert_eq!(omitted.run_as, RunAsPrincipal::CallingUser);
    assert!(omitted.widens_authorisation());
    assert_eq!(omitted.permits_role("admin"), Some(true));
    assert_eq!(omitted.permits_role("guest"), Some(false));

    let named = parse_iapp_action_metadata([("run-as", "admin")]).expect("well-formed");
    assert_eq!(named.run_as, RunAsPrincipal::Account("admin".to_owned()));
    assert!(!named.widens_authorisation());
    assert_eq!(named.permits_role("admin"), None, "no role-acl declared");

    let none_acl =
        parse_iapp_action_metadata([("role-acl", "none"), ("run-as", "none")]).expect("ok");
    assert_eq!(none_acl.role_acl, Some(Vec::new()));
    assert_eq!(none_acl.permits_role("admin"), Some(false));
    assert_eq!(none_acl.run_as, RunAsPrincipal::Unknown);
    assert!(none_acl.widens_authorisation());
}

/// Malformed and impossible declarations are typed errors, not silent
/// unbounded ranges.
#[test]
fn malformed_bounds_are_rejected() {
    assert_eq!(
        parse_iapp_action_metadata([("requires-bigip-version-min", "13.1.0-hotfix")]),
        Err(IAppMetadataError::InvalidBigIpBound {
            property: "requires-bigip-version-min",
            spelling: "13.1.0-hotfix".to_owned(),
        })
    );
    assert_eq!(
        parse_iapp_action_metadata([
            ("requires-bigip-version-min", "17.1.0"),
            ("requires-bigip-version-max", "13.1.0"),
        ]),
        Err(IAppMetadataError::EmptyBigIpInterval {
            min: "17.1.0".to_owned(),
            max: "13.1.0".to_owned(),
        })
    );
    let unbounded = IAppActionOverlay::unconstrained();
    assert!(unbounded.bigip_range.contains(&version("21.1.0.1")));
    assert!(unbounded.bigip_range.contains(&version("11.5.0")));
    assert_eq!(unbounded.permits_role("admin"), None);
    assert!(unbounded.widens_authorisation());
}
