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

use std::collections::HashMap;
use std::sync::LazyLock;

use tcl_registry::base_objects::base_object_identities;
use tcl_registry::profile_defaults::{profile_tmsh_kind, profiles_with_defaults};

use crate::lint::ModelView;
use crate::model::BigipVirtualServer;

use super::reference_candidates;

// A present key can identify a profile whose kind is unknown or ambiguous.
type KindsByName<'a> = HashMap<&'a str, Option<&'static str>>;

static KINDS_BY_TMSH_HEADER: LazyLock<KindsByName<'static>> = LazyLock::new(|| {
    let mut kinds = HashMap::new();
    for name in profiles_with_defaults() {
        if let Some(kind) = profile_tmsh_kind(name).and_then(|header| header.strip_prefix("ltm ")) {
            record_kind(&mut kinds, kind, Some(name));
        }
    }
    kinds
});

static FACTORY_PROFILES: LazyLock<KindsByName<'static>> = LazyLock::new(|| {
    let mut kinds = HashMap::new();
    for (module, kind, name) in base_object_identities() {
        if module == "ltm" && kind.starts_with("profile ") {
            let name = name.strip_prefix("/Common/").unwrap_or(name);
            record_kind(&mut kinds, name, kind_for_header(kind));
        }
    }
    kinds
});

pub(super) struct ActiveProfileStack {
    pub(super) names: Vec<&'static str>,
    pub(super) complete: bool,
}

pub(super) struct ProfileKinds<'a> {
    definitions: KindsByName<'a>,
    default_partition: &'a str,
}

impl<'a> ProfileKinds<'a> {
    pub(super) fn from_model(view: &ModelView<'a>) -> Self {
        let mut definitions = HashMap::new();
        for (_, object) in view.generic_object_keys {
            if object.module == "ltm" && object.object_type.starts_with("profile ") {
                record_kind(
                    &mut definitions,
                    object.identifier.as_str(),
                    kind_for_header(&object.object_type),
                );
            }
        }
        for (path, _) in view.profiles.iter() {
            definitions.entry(path).or_insert(None);
        }
        Self {
            definitions,
            default_partition: view.default_partition,
        }
    }

    pub(super) fn stack_for(&self, server: &BigipVirtualServer) -> ActiveProfileStack {
        let mut names = Vec::new();
        let mut complete = server.profiles.operator.is_none();
        for reference in server.profiles.paths() {
            match self.kind_for_reference(&reference, server) {
                Some(kind) if !names.contains(&kind) => names.push(kind),
                Some(_) => {}
                None => complete = false,
            }
        }
        // Standard non-UDP virtual servers can inherit the TCP profile.
        if !names.contains(&"TCP") && !server.ip_protocol.eq_ignore_ascii_case("udp") {
            names.push("TCP");
        }
        ActiveProfileStack { names, complete }
    }

    fn kind_for_reference(
        &self,
        reference: &str,
        server: &BigipVirtualServer,
    ) -> Option<&'static str> {
        for path in reference_candidates(reference, &server.full_path, self.default_partition) {
            if let Some(kind) = self.definitions.get(path.as_str()) {
                return *kind;
            }
            if let Some(kind) = path
                .strip_prefix("/Common/")
                .and_then(|name| FACTORY_PROFILES.get(name))
            {
                return *kind;
            }
        }
        None
    }
}

fn record_kind<'a>(kinds: &mut KindsByName<'a>, key: &'a str, kind: Option<&'static str>) {
    kinds
        .entry(key)
        .and_modify(|current| {
            if *current != kind {
                *current = None;
            }
        })
        .or_insert(kind);
}

fn kind_for_header(header: &str) -> Option<&'static str> {
    KINDS_BY_TMSH_HEADER.get(header).copied().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_headers_and_factory_identities_make_a_complete_profile_stack() {
        let config = crate::parser::driver::parse_bigip_conf(
            "ltm profile http2 /Tenant/custom_h2 { }\n\
             ltm profile tcp /Tenant/conflict { }\n\
             ltm profile http /Tenant/conflict { }\n\
             ltm virtual /Tenant/h2 { profiles { custom_h2 { } } }\n\
             ltm virtual /Common/factory { profiles { /Common/http { } /Common/tcp { } } }\n\
             ltm virtual /Common/empty { }\n\
             ltm virtual /Common/unknown { profiles { /Common/vendor_profile { } } }\n\
             ltm virtual /Tenant/ambiguous { profiles { conflict { } } }\n",
            "Common",
        );
        let view = ModelView::build(&config);
        let profiles = ProfileKinds::from_model(&view);
        let stack = |path| profiles.stack_for(view.virtual_servers.get(path).unwrap());

        let h2 = stack("/Tenant/h2");
        assert_eq!(h2.names, ["HTTP2", "TCP"]);
        assert!(h2.complete);
        let registry = tcl_registry::profiles::ProfileRegistry::build();
        assert!(registry.stack_satisfies(&["HTTP"], &h2.names));

        let factory = stack("/Common/factory");
        assert_eq!(factory.names, ["HTTP", "TCP"]);
        assert!(factory.complete);

        let empty = stack("/Common/empty");
        assert_eq!(empty.names, ["TCP"]);
        assert!(empty.complete);

        assert!(!stack("/Common/unknown").complete);
        assert!(!stack("/Tenant/ambiguous").complete);
    }
}
