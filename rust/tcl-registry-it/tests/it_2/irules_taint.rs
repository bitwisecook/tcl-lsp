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

use tcl_dialect::model::{Family, SurfaceQuery};
use tcl_registry::CommandRegistry;
use tcl_registry::taint::{
    TaintColour, classify_taint_sinks, is_taint_source, setter_constraints, taint_source_colour,
    taint_transform, taint_transform_for_call,
};

fn irules_registry() -> CommandRegistry {
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    registry
}

#[test]
fn http_uri_is_an_irules_source() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    assert!(is_taint_source(
        registry.facts(),
        "HTTP::uri",
        &[],
        Some(SurfaceQuery::any_release(Family::F5Irules))
    ));
}

#[test]
fn http_uri_is_a_source_only_where_its_spec_is_loaded() {
    crate::install_surfaces();
    // The iRules getters' index is global, so a getter counts only where
    // its own spec is visible: not under plain Tcl, where `HTTP::uri` is
    // an unknown command, and in a registry that loaded the iRules set.
    let registry = CommandRegistry::build_default();
    assert!(!is_taint_source(registry.facts(), "HTTP::uri", &[], None));
    assert!(is_taint_source(
        irules_registry().facts(),
        "HTTP::uri",
        &[],
        None
    ));
}

#[test]
fn http_path_source_colour_is_path_prefixed() {
    crate::install_surfaces();
    // The getter form carries `PATH_PREFIXED`, augmented to
    // `NON_DASH_PREFIXED` — the option-injection-safe colour set.
    let registry = irules_registry();
    let colour = taint_source_colour(registry.facts(), "HTTP::path", &[], None).unwrap();
    assert!(colour.contains(TaintColour::TAINTED));
    assert!(colour.contains(TaintColour::PATH_PREFIXED));
    assert!(colour.contains(TaintColour::NON_DASH_PREFIXED));
}

#[test]
fn a_getter_called_with_only_its_own_flags_keeps_its_colour() {
    crate::install_surfaces();
    // The flag list is the iRules spec's own, so the iRules commands are loaded.
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let flagged =
        taint_source_colour(registry.facts(), "HTTP::path", &["-normalized"], None).unwrap();
    assert!(flagged.contains(TaintColour::TAINTED | TaintColour::PATH_PREFIXED));
    // An operand that is not one of the command's flags is not the getter form.
    let other = taint_source_colour(registry.facts(), "HTTP::header", &["host"], None).unwrap();
    assert_eq!(other, TaintColour::TAINTED);
}

#[test]
fn ip_and_port_source_colours_are_augmented() {
    crate::install_surfaces();
    // IP / port getters prove NON_DASH_PREFIXED + CRLF_FREE +
    // SHELL_ATOM on top of their IP_ADDRESS / PORT colour.
    let registry = irules_registry();
    let ip = taint_source_colour(registry.facts(), "IP::client_addr", &[], None).unwrap();
    assert!(
        ip.contains(TaintColour::IP_ADDRESS | TaintColour::CRLF_FREE | TaintColour::SHELL_ATOM)
    );
    let port = taint_source_colour(registry.facts(), "TCP::remote_port", &[], None).unwrap();
    assert!(port.contains(TaintColour::PORT | TaintColour::NON_DASH_PREFIXED));
}

#[test]
fn plain_irules_source_is_bare_tainted() {
    crate::install_surfaces();
    // A prefix-matched getter without a special colour is plain
    // TAINTED — no mitigating colours.
    let registry = irules_registry();
    let colour = taint_source_colour(registry.facts(), "HTTP::header", &["host"], None).unwrap();
    assert_eq!(colour, TaintColour::TAINTED);
}

/// The sanitising transforms (`URI::encode`,
/// `file join`/`file normalize`) resolve through the accessors,
/// command- and subcommand-level.
#[test]
fn transforms_are_populated() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    assert_eq!(
        taint_transform(&registry, "URI::encode", None),
        Some(TaintColour::URL_ENCODED.union(TaintColour::CRLF_FREE))
    );
    assert_eq!(
        taint_transform_for_call(
            registry.facts(),
            "string",
            &["map", r#"{& &amp; < &lt; > &gt; {"} &quot; ' &#39;}"#, "$x"],
        ),
        Some(TaintColour::HTML_ESCAPED)
    );
    assert_eq!(
        taint_transform_for_call(registry.facts(), "string", &["map", r"{\r {} \n {}}", "$x"]),
        Some(TaintColour::CRLF_FREE)
    );
    assert_eq!(
        taint_transform_for_call(
            registry.facts(),
            "string",
            &[
                "map",
                r#"{\r {} \n {} & &amp; < &lt; > &gt; {"} &quot; ' &#39;}"#,
                "$x"
            ],
        ),
        Some(TaintColour::CRLF_FREE.union(TaintColour::HTML_ESCAPED))
    );
    // Tcl folds `\<newline>` in a braced word to one space, shifting the
    // pairs: this mapping turns `&amp;svg/onload=alert()&lt;` back into
    // `<svg/onload=alert()>` (tclsh 8.4 and 9.1), so it proves nothing.
    let shifted = "{0\\\n1 2 & &amp; < &lt; > &gt; {\"} &quot; ' &#39; 3\\\n4 5}";
    assert_eq!(
        taint_transform_for_call(registry.facts(), "string", &["map", shifted, "$x"]),
        None
    );
    for partial in [
        "{< &lt; > &gt;}",
        r#"{& & < &lt; > &gt; {"} &quot; ' &#39;}"#,
        r#"{& &amp < &lt; > &gt; {"} &quot; ' &#39;}"#,
        r#"{& &amp; < <b> > &gt; {"} &quot; ' &#39;}"#,
    ] {
        assert_eq!(
            taint_transform_for_call(registry.facts(), "string", &["map", partial, "$x"]),
            None,
            "{partial}"
        );
    }
    assert_eq!(
        taint_transform(&registry, "file", Some("join")),
        Some(TaintColour::PATH_JOINED)
    );
    assert_eq!(
        taint_transform(&registry, "file", Some("normalize")),
        Some(TaintColour::PATH_NORMALISED)
    );
}

/// `HTTP::cookie insert` is an IRULE3002 sink but
/// `HTTP::cookie domain` is not (subcommand-qualified).
#[test]
fn cookie_output_sink_is_subcommand_qualified() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let dialect = Some(SurfaceQuery::any_release(Family::F5Irules));
    let insert = classify_taint_sinks(registry.facts(), "HTTP::cookie", Some("insert"), dialect);
    assert_eq!(insert.output_sink, Some("IRULE3002"));
    assert!(insert.output_sink_is_subcommand_qualified);

    let domain = classify_taint_sinks(registry.facts(), "HTTP::cookie", Some("domain"), dialect);
    assert_eq!(domain.output_sink, None);
}

/// a unique-prefix abbreviation of a sink subcommand
/// (`HTTP::cookie ins` ⇒ `insert`) must still be classified as the
/// IRULE3002 sink — an exact `contains` let it dodge the check.
#[test]
fn cookie_output_sink_matches_prefix_abbreviation() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let dialect = Some(SurfaceQuery::any_release(Family::F5Irules));
    for abbr in ["ins", "inse", "insert", "rep", "replace"] {
        let info = classify_taint_sinks(registry.facts(), "HTTP::cookie", Some(abbr), dialect);
        assert_eq!(
            info.output_sink,
            Some("IRULE3002"),
            "`HTTP::cookie {abbr}` should resolve to a sink",
        );
    }
    // A non-sink subcommand (and its abbreviation) still isn't a sink.
    let dom = classify_taint_sinks(registry.facts(), "HTTP::cookie", Some("dom"), dialect);
    assert_eq!(dom.output_sink, None);
}

/// The registry-driven setter-constraint table is
/// populated for `HTTP::uri` / `HTTP::path`.
#[test]
fn setter_constraints_are_populated() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let uri = setter_constraints(registry.facts(), "HTTP::uri");
    assert_eq!(uri.len(), 1);
    assert_eq!(uri[0].required_prefix, "/");
    assert_eq!(uri[0].code.as_str(), "IRULE3101");
    assert_eq!(setter_constraints(registry.facts(), "HTTP::path").len(), 1);
}
