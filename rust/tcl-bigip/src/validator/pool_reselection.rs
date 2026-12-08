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

//! Validate reselection of a pinned member on the measured profile stack.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};

use tcl_irules::pool_reselection::{PoolReselectionSite, pool_reselection_site};
use tcl_lexer::Span;

use crate::lint::member_iter;
use crate::model::{BigipPool, BigipPoolMember};
use crate::value::Address;

use super::response_commitment::{attachments, measured_builtin_profiles};
use super::{
    ConfigDiagnostic, ConfigDiagnosticSubject, DiagCode, DiagSeverity, ModelView,
    RuleDiagnosticSink, RuleDocuments,
};

pub(super) fn check(
    view: &ModelView<'_>,
    documents: &RuleDocuments<'_>,
    emit: &mut RuleDiagnosticSink<'_>,
) {
    // A local definition can override a factory profile with the same path.
    if ["/Common/http", "/Common/tcp"]
        .into_iter()
        .any(|name| view.profiles.contains_key(name))
    {
        return;
    }
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let mut cache = HashMap::<&str, Option<PoolReselectionSite>>::new();
    for (_, server) in view.virtual_servers.iter() {
        if !measured_builtin_profiles(view, server)
            || !server.persist.is_empty()
            // registry-axis-ok: irreducible — a BIG-IP configuration value for fallback persistence; until never
            || !matches!(server.fallback_persistence.as_str(), "" | "none")
        {
            continue;
        }
        let Some(rules) = attachments(view, server) else {
            continue;
        };
        let [rule] = rules.as_slice() else { continue };
        let Some(ranges) = documents.ranges(rule) else {
            continue;
        };
        let Some(site) = cache.entry(rule.full_path.as_str()).or_insert_with(|| {
            let source = tcl_lexer::normalise_lone_cr(&rule.source);
            pool_reselection_site(&source, registry)
        }) else {
            continue;
        };
        let Some((code, message, span)) = finding(view, &server.full_path, site) else {
            continue;
        };
        emit(
            &rule.full_path,
            ConfigDiagnostic {
                code: code.as_str().to_owned(),
                message,
                severity: DiagSeverity::Hint,
                subject: ConfigDiagnosticSubject::IRule,
                range: ranges.range(span.start() as usize, span.end() as usize),
            },
        );
    }
}

fn finding(
    view: &ModelView<'_>,
    virtual_name: &str,
    evidence: &PoolReselectionSite,
) -> Option<(DiagCode, String, Span)> {
    match evidence {
        PoolReselectionSite::Bare(site) => {
            let pool = view.pools.get(&site.pool)?;
            known_pool_member(pool, site.address, site.port).then(|| (
                DiagCode::Bigip6046,
                format!(
                    "On virtual server '{virtual_name}' (BIG-IP 21.1.0.1), if pinned member {}:{} of pool '{}' fails, this bare LB::reselect can select the same member again. An explicit pool or member can choose a live alternative.",
                    site.address, site.port, site.pool,
                ),
                site.reselect,
            ))
        }
        PoolReselectionSite::QueuedRead(site) => {
            let active_pool = view.pools.get(&site.pool)?;
            let queued_pool = view.pools.get(&site.queued_pool)?;
            (known_pool_member(active_pool, site.address, site.active_port)
                && known_pool_member(queued_pool, site.queued_address, site.queued_port)
                && (site.address != site.queued_address
                    || site.active_port != site.queued_port)).then(|| (
                DiagCode::Bigip6047,
                format!(
                    "On virtual server '{virtual_name}' (BIG-IP 21.1.0.1), if pinned member {}:{} of pool '{}' fails, this LB::server read in LB_FAILED still sees that member. The requested member {}:{} of pool '{}' becomes visible in LB_SELECTED if selection succeeds.",
                    site.address, site.active_port, site.pool, site.queued_address, site.queued_port, site.queued_pool,
                ),
                site.read,
            ))
        }
    }
}

fn known_pool_member(pool: &BigipPool, address: Ipv4Addr, port: u16) -> bool {
    // The experiment used the default reselection and service-down policies.
    if pool.members.operator.is_some()
        || !matches!(pool.reselect_tries.as_str(), "" | "0")
        // registry-axis-ok: irreducible — a BIG-IP pool configuration value for service-down-action; until never
        || !matches!(pool.service_down_action.as_str(), "" | "none")
    {
        return false;
    }
    member_iter(pool)
        .filter(|member| member_endpoint(member) == Some((address, port)))
        .count()
        == 1
}

fn member_endpoint(member: &BigipPoolMember) -> Option<(Ipv4Addr, u16)> {
    let name = member.name.rsplit('/').next()?;
    let (_, service) = name.rsplit_once(':')?;
    let port = service.parse::<u16>().ok()?;
    if member.port != 0 && member.port != i64::from(port) {
        return None;
    }
    let named_endpoint = name.parse::<SocketAddrV4>().ok();
    let address = match &member.address {
        Some(Address::Ip(ip)) if ip.route_domain.is_none() => {
            let IpAddr::V4(address) = ip.addr else {
                return None;
            };
            if named_endpoint.is_some_and(|named| *named.ip() != address) {
                return None;
            }
            address
        }
        None => *named_endpoint?.ip(),
        _ => return None,
    };
    Some((address, port))
}
