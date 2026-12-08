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

//! Apply measured request response semantics to attached iRule handlers.

use std::collections::{HashMap, HashSet};

use tcl_irules::response_commitment::{ResponseHandler, find_response_reads, response_handlers};

use super::{
    ConfigDiagnostic, ConfigDiagnosticSubject, DiagCode, DiagSeverity, ModelView, ProfileType,
    RuleDiagnosticSink, RuleDocuments, resolve_name,
};
use crate::model::{BigipRule, BigipVirtualServer};

pub(super) fn check(
    view: &ModelView<'_>,
    documents: &RuleDocuments<'_>,
    emit: &mut RuleDiagnosticSink<'_>,
) {
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let mut cache = HashMap::<&str, Option<Vec<ResponseHandler>>>::new();
    for (_, server) in view.virtual_servers.iter() {
        if !measured_profile(view, server) {
            continue;
        }
        let Some(rules) = attachments(view, server) else {
            continue;
        };
        for rule in &rules {
            cache.entry(&rule.full_path).or_insert_with(|| {
                response_handlers(&tcl_lexer::normalise_lone_cr(&rule.source), registry)
            });
        }
        let Some(handlers): Option<Vec<_>> = rules
            .iter()
            .map(|rule| cache.get(rule.full_path.as_str())?.as_deref())
            .collect()
        else {
            continue;
        };
        if builtin_profile_attachments(server) {
            super::request_collection::check(server, &rules, &handlers, documents, emit);
        }
        for finding in find_response_reads(&handlers) {
            let reader = rules[finding.consumer];
            let origin = rules[finding.origin];
            let Some(ranges) = documents.ranges(reader) else {
                continue;
            };
            let severity = if finding.certain {
                DiagSeverity::Warning
            } else {
                DiagSeverity::Hint
            };
            let reach = if finding.certain { "runs" } else { "can run" };
            emit(
                &reader.full_path,
                ConfigDiagnostic {
                    code: DiagCode::Bigip6040.as_str().to_owned(),
                    message: format!(
                        "On virtual server '{}' (BIG-IP 21.1.0.1), this HTTP_REQUEST read {reach} after a local response from '{}' and fails on that request.",
                        server.full_path, origin.full_path
                    ),
                    severity,
                    subject: ConfigDiagnosticSubject::IRule,
                    range: ranges.range(finding.read.start() as usize, finding.read.end() as usize),
                },
            );
        }
    }
}

pub(super) fn measured_profile(view: &ModelView<'_>, server: &BigipVirtualServer) -> bool {
    if !server.policies.is_empty()
        || server.profiles.operator.is_some()
        || !(server.ip_protocol.is_empty() || server.ip_protocol.eq_ignore_ascii_case("tcp"))
    {
        return false;
    }
    let mut http = false;
    let mut tcp = false;
    for path in server.profiles.paths() {
        let profile =
            if let Some(found) = resolve_name(&path, &view.profiles, view.default_partition) {
                view.profiles
                    .get(&found)
                    .map(|profile| profile.profile_type)
            } else {
                match path.as_str() {
                    "/Common/http" => Some(ProfileType::Http),
                    "/Common/tcp" => Some(ProfileType::Tcp),
                    _ => None,
                }
            };
        match profile {
            Some(ProfileType::Http) if !http => http = true,
            Some(ProfileType::Tcp) if !tcp => tcp = true,
            _ => return false,
        }
    }
    http && tcp
}

/// The standard TCP and HTTP profile pair used for the measured observations.
pub(super) fn measured_builtin_profiles(view: &ModelView<'_>, server: &BigipVirtualServer) -> bool {
    measured_profile(view, server) && builtin_profile_attachments(server)
}

fn builtin_profile_attachments(server: &BigipVirtualServer) -> bool {
    server
        .profiles
        .paths()
        .iter()
        .all(|path| matches!(path.as_str(), "/Common/tcp" | "/Common/http"))
        && server.profiles.items.iter().all(|item| {
            let mut words = item.body.split_ascii_whitespace();
            match words.next() {
                None => true,
                // registry-axis-ok: irreducible — context all is a BIG-IP profile attachment property, not a Tcl command; until never
                Some("context") => words.next() == Some("all") && words.next().is_none(),
                _ => false,
            }
        })
}

pub(super) fn attachments<'a>(
    view: &ModelView<'a>,
    server: &BigipVirtualServer,
) -> Option<Vec<&'a BigipRule>> {
    if server.rules.is_empty() || server.rules.operator.is_some() {
        return None;
    }
    let mut seen = HashSet::new();
    server
        .rules
        .paths()
        .into_iter()
        .map(|path| {
            let resolved = resolve_name(&path, &view.rules, view.default_partition)?;
            if !seen.insert(resolved.clone()) {
                return None;
            }
            view.rules.get(&resolved)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validator::validate_bigip_source;
    use tcl_lexer::LineIndex;

    const COMMIT: &str = "when HTTP_REQUEST priority 100 {
        HTTP::respond 200 content ok
        return
    }";
    const READ: &str = "when HTTP_REQUEST priority 900 {
        set value [HTTP::header X-Probe]
    }";

    fn source(release: &str, a: &str, b: &str, profiles: &str, rules: &str) -> String {
        format!(
            "#TMSH-VERSION: {release}\n\
             ltm rule /Common/a {{ {a} }}\n\
             ltm rule /Common/b {{ {b} }}\n\
             ltm virtual /Common/v {{\n\
                 ip-protocol tcp\n\
                 profiles {{ {profiles} }}\n\
                 rules {{ {rules} }}\n\
             }}\n"
        )
    }

    fn findings(source: &str) -> Vec<ConfigDiagnostic> {
        validate_bigip_source(source, "Common")
            .into_iter()
            .filter(|item| item.code == "BIGIP6040")
            .collect()
    }

    #[test]
    fn priorities_override_attachment_order_and_ranges_track_the_header() {
        let text = source(
            "21.1.0.1",
            COMMIT,
            READ,
            "/Common/tcp { } /Common/http { }",
            "/Common/b /Common/a",
        );
        let [found] = findings(&text).try_into().expect("one response hazard");
        assert_eq!(found.severity, DiagSeverity::Warning);
        assert!(found.message.contains("/Common/a"));
        let lines = LineIndex::new(&text);
        let span = found.range.to_span(&text, &lines);
        assert_eq!(
            &text[span.start() as usize..span.end() as usize],
            "HTTP::header"
        );
    }

    #[test]
    fn attachment_order_guards_and_scope_limit_the_finding() {
        let a = COMMIT.replace("priority 100", "priority 500");
        let b = READ.replace("priority 900", "priority 500");
        let profiles = "/Common/tcp { } /Common/http { }";
        let scan =
            |release, a, b, profiles, rules| findings(&source(release, a, b, profiles, rules));
        assert_eq!(
            scan("21.1.0.1", &a, &b, profiles, "/Common/a /Common/b").len(),
            1
        );
        assert!(scan("21.1.0.1", &a, &b, profiles, "/Common/b /Common/a").is_empty());
        assert!(scan("21.1.0.1", &a, &b, profiles, "/Common/b").is_empty());
        assert!(scan("21.1.0.0", &a, &b, profiles, "/Common/a /Common/b").is_empty());
        assert!(scan("21.1.0.1", &a, &b, "/Common/tcp { }", "/Common/a /Common/b").is_empty());
        let guarded = b.replace(
            "set value",
            "if {[HTTP::has_responded]} { return }; set value",
        );
        assert!(scan("21.1.0.1", &a, &guarded, profiles, "/Common/a /Common/b").is_empty());

        let conditional = a.replace(
            "HTTP::respond",
            r#"if {[HTTP::path] ne "/marked"} { return }; HTTP::respond"#,
        );
        let [hazard] = scan(
            "21.1.0.1",
            &conditional,
            &b,
            profiles,
            "/Common/a /Common/b",
        )
        .try_into()
        .expect("one conditional response hazard");
        assert_eq!(hazard.severity, DiagSeverity::Hint);
        assert!(hazard.message.contains("can run"));
    }
}
