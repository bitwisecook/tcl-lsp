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

use super::*;
use tcl_model::side_effects::{
    CommandSideEffects, ConnectionSide, EffectRegion, SideEffect, StorageScope, StorageType,
    target_to_region,
};
use tcl_registry::side_effects::SideEffectTarget;

#[test]
fn http_targets_map_to_http_state_region() {
    for target in [
        SideEffectTarget::HttpHeader,
        SideEffectTarget::HttpBody,
        SideEffectTarget::HttpStatus,
        SideEffectTarget::HttpUri,
        SideEffectTarget::HttpCookie,
        SideEffectTarget::HttpMethod,
        SideEffectTarget::Http2State,
    ] {
        assert_eq!(
            target_to_region(target, StorageScope::Unknown),
            EffectRegion::HTTP_STATE,
            "{target:?}"
        );
    }
}

#[test]
fn response_commit_is_both_response_and_http_state() {
    let r = target_to_region(SideEffectTarget::ResponseCommit, StorageScope::Unknown);
    assert!(r.contains(EffectRegion::RESPONSE_LIFECYCLE));
    assert!(r.contains(EffectRegion::HTTP_STATE));
}

#[test]
fn variable_scope_distinguishes_global_vs_local() {
    assert_eq!(
        target_to_region(SideEffectTarget::Variable, StorageScope::Global),
        EffectRegion::GLOBAL_STATE
    );
    assert_eq!(
        target_to_region(SideEffectTarget::Variable, StorageScope::Namespace),
        EffectRegion::GLOBAL_STATE
    );
    assert_eq!(
        target_to_region(SideEffectTarget::Variable, StorageScope::ProcLocal),
        EffectRegion::NONE
    );
}

#[test]
fn external_io_is_not_compiler_tracked() {
    assert_eq!(
        target_to_region(SideEffectTarget::FileIo, StorageScope::FileSystem),
        EffectRegion::NONE
    );
    assert_eq!(
        target_to_region(SideEffectTarget::NetworkIo, StorageScope::NetworkSocket),
        EffectRegion::NONE
    );
    assert_eq!(
        target_to_region(SideEffectTarget::LogIo, StorageScope::LogOutput),
        EffectRegion::NONE
    );
}

#[test]
fn unknown_targets_fall_through() {
    assert_eq!(
        target_to_region(SideEffectTarget::Unknown, StorageScope::Unknown),
        EffectRegion::UNKNOWN_STATE
    );
    assert_eq!(
        target_to_region(SideEffectTarget::SessionTable, StorageScope::Unknown),
        EffectRegion::UNKNOWN_STATE
    );
}

#[test]
fn effect_region_supports_bitwise_combine() {
    let combined = EffectRegion::HTTP_STATE | EffectRegion::GLOBAL_STATE;
    assert!(combined.contains(EffectRegion::HTTP_STATE));
    assert!(combined.contains(EffectRegion::GLOBAL_STATE));
    assert!(!combined.contains(EffectRegion::UNKNOWN_STATE));
}

// SideEffect / CommandSideEffects.

#[test]
fn side_effect_new_defaults() {
    let e = SideEffect::new(SideEffectTarget::Variable, true, false);
    assert_eq!(e.target, SideEffectTarget::Variable);
    assert!(e.reads);
    assert!(!e.writes);
    assert_eq!(e.storage_type, StorageType::Unknown);
    assert_eq!(e.scope, StorageScope::Unknown);
    assert_eq!(e.connection_side, ConnectionSide::None);
    assert!(e.namespace.is_none());
    assert!(e.dialect.is_none());
    assert!(e.key.is_none());
    assert!(e.subtable.is_none());
}

#[test]
fn command_side_effects_pure_constant() {
    let cse = CommandSideEffects::pure();
    assert!(cse.pure);
    assert!(cse.deterministic);
    assert_eq!(cse.effects, [] as [tcl_model::side_effects::SideEffect; 0]);
    assert!(!cse.dynamic_barrier);
    assert!(!cse.reads_any());
    assert!(!cse.writes_any());
}

#[test]
fn command_side_effects_unknown_write_constant() {
    let cse = CommandSideEffects::unknown_write();
    assert!(!cse.pure);
    assert_eq!(cse.effects.len(), 1);
    assert_eq!(cse.effects[0].target, SideEffectTarget::Unknown);
    assert!(cse.effects[0].writes);
    assert!(cse.writes_any());
}

#[test]
fn command_side_effects_dynamic_barrier_flag() {
    let cse = CommandSideEffects::dynamic_barrier();
    assert!(cse.dynamic_barrier);
    let (_, w) = cse.to_effect_regions();
    assert!(w.contains(EffectRegion::UNKNOWN_STATE));
}

#[test]
fn affects_reads_writes_target_helpers() {
    let cse = CommandSideEffects {
        effects: vec![
            SideEffect::new(SideEffectTarget::HttpHeader, true, false),
            SideEffect::new(SideEffectTarget::Variable, false, true),
        ],
        ..CommandSideEffects::default()
    };
    assert!(cse.affects_target(SideEffectTarget::HttpHeader));
    assert!(cse.affects_target(SideEffectTarget::Variable));
    assert!(!cse.affects_target(SideEffectTarget::FileIo));
    assert!(cse.reads_target(SideEffectTarget::HttpHeader));
    assert!(!cse.reads_target(SideEffectTarget::Variable));
    assert!(cse.writes_target(SideEffectTarget::Variable));
}

#[test]
fn to_effect_regions_unions_reads_and_writes() {
    let mut global_var = SideEffect::new(SideEffectTarget::Variable, false, true);
    global_var.scope = StorageScope::Global;
    let cse = CommandSideEffects {
        effects: vec![
            SideEffect::new(SideEffectTarget::HttpHeader, true, false),
            global_var,
        ],
        ..CommandSideEffects::default()
    };
    let (r, w) = cse.to_effect_regions();
    assert!(r.contains(EffectRegion::HTTP_STATE));
    assert!(w.contains(EffectRegion::GLOBAL_STATE));
    assert!(!w.contains(EffectRegion::HTTP_STATE));
}

// Scope + storage-type inference.

#[test]
fn scope_proc_local_for_bare_names() {
    let (s, ns) = scope_from_varname("x");
    assert_eq!(s, StorageScope::ProcLocal);
    assert!(ns.is_none());
}

#[test]
fn static_spelling_is_an_ordinary_tcl_namespace() {
    let (s, ns) = scope_from_varname("static::counter");
    assert_eq!(s, StorageScope::Namespace);
    assert_eq!(ns.as_deref(), Some("::static"));
}

#[test]
fn scope_global_for_root_qualified() {
    let (s, ns) = scope_from_varname("::var");
    assert_eq!(s, StorageScope::Global);
    assert_eq!(ns.as_deref(), Some("::"));
}

#[test]
fn scope_namespace_for_qualified_with_segments() {
    let (s, ns) = scope_from_varname("::foo::bar::var");
    assert_eq!(s, StorageScope::Namespace);
    assert_eq!(ns.as_deref(), Some("::foo::bar"));
}

#[test]
fn scope_namespace_single_segment() {
    let (s, ns) = scope_from_varname("::foo::var");
    assert_eq!(s, StorageScope::Namespace);
    assert_eq!(ns.as_deref(), Some("::foo"));
}

#[test]
fn effects_filtered_by_scope_and_side() {
    let mut client_hdr = SideEffect::new(SideEffectTarget::HttpHeader, true, false);
    client_hdr.connection_side = ConnectionSide::Client;
    let mut server_hdr = SideEffect::new(SideEffectTarget::HttpHeader, true, false);
    server_hdr.connection_side = ConnectionSide::Server;
    let cse = CommandSideEffects {
        effects: vec![client_hdr, server_hdr],
        ..CommandSideEffects::default()
    };
    assert_eq!(cse.effects_on_side(ConnectionSide::Client).len(), 1);
    assert_eq!(cse.effects_on_side(ConnectionSide::Server).len(), 1);
    assert_eq!(cse.effects_in_scope(StorageScope::Global).len(), 0);
}
