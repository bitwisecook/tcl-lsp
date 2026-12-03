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

use tcl_registry::CommandRegistry;
use tcl_registry::taint::{
    TaintColour, classify_taint_sinks, is_sanitiser, is_taint_source, taint_sink_safe_colour,
    taint_source_colour, taint_transform, taint_transform_for_call,
};

fn switch_coerced(release: Option<&str>, args: &[&str]) -> Vec<usize> {
    let registry = CommandRegistry::build_default();
    let profile =
        release.map(|name| tcl_dialect::DialectProfile::find(name).expect("catalogue profile"));
    let spec = registry.get("switch").expect("switch in registry");
    spec.taint_numeric_coercion
        .expect("switch declares its numeric coercion")
        .coerced_args(
            spec,
            args,
            profile.map(tcl_dialect::DialectProfile::surface_query),
        )
}

#[test]
fn gets_is_a_taint_source() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(is_taint_source(registry.facts(), "gets", &["stdin"], None));
}

#[test]
fn chan_gets_is_a_taint_source() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(is_taint_source(
        registry.facts(),
        "chan",
        &["gets", "stdin"],
        None
    ));
}

#[test]
fn chan_configure_is_not_a_taint_source() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(!is_taint_source(
        registry.facts(),
        "chan",
        &["configure", "$ch"],
        None
    ));
}

#[test]
fn non_source_has_no_source_colour() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(taint_source_colour(registry.facts(), "string", &["length", "$x"], None).is_none());
}

/// `string map` earns `CRLF_FREE` only from a mapping that provably
/// deletes both characters, and only when that mapping is a braced
/// literal this pass can read.
#[test]
fn string_map_claims_crlf_free_only_for_a_crlf_deleting_mapping() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let colour = |args: &[&str]| taint_transform_for_call(registry.facts(), "string", args);
    let crlf = r#"{"\n" "" "\r" ""}"#;
    assert_eq!(
        colour(&["map", crlf, "$x"]),
        Some(TaintColour::CRLF_FREE),
        "the CR/LF-deleting mapping proves the colour",
    );
    assert_eq!(
        colour(&["map", "-nocase", crlf, "$x"]),
        Some(TaintColour::CRLF_FREE),
        "-nocase only widens what the keys match",
    );
    // Reordered pairs and extra pairs still prove it, as long as no value
    // reintroduces a CR or LF.
    assert_eq!(
        colour(&["map", r#"{"\r" "" "\n" "" & "&amp;"}"#, "$x"]),
        Some(TaintColour::CRLF_FREE),
    );
    for refuted in [
        "{a b}",
        r#"{"\n" ""}"#,
        r#"{"\r" ""}"#,
        // A value that puts a newline back.
        r#"{"\n" "" "\r" "x
y"}"#,
        // Odd length is not a mapping at all.
        r#"{"\n" "" "\r"}"#,
        // Not a braced literal: the mapping is unknown here.
        "$m",
        "[crlf_map]",
    ] {
        assert_eq!(
            colour(&["map", refuted, "$x"]),
            None,
            "{refuted} must prove nothing",
        );
    }
    // The mapping is read by position, so a dynamic mapping over a braced
    // *subject* proves nothing — the braced word there is the text being
    // rewritten, and the rewriting is what nobody can see.
    //
    // tclsh 8.6.18 and 9.0.4: `set m [list X "a\nb"]; string map $m
    // {"\n" "" "\r" "" X}` yields a string containing a newline.
    assert_eq!(colour(&["map", "$m", crlf]), None);
    assert_eq!(colour(&["map", "-nocase", "$m", crlf]), None);
    // Nor does a call whose shape is not `?-nocase? mapping string`.
    assert_eq!(colour(&["map", crlf]), None, "no subject word");
    assert_eq!(colour(&["map", crlf, "$x", "extra"]), None, "extra word");
    // Another `string` subcommand carries no transform at all.
    assert_eq!(colour(&["range", "$x", "0", "5"]), None);
}

#[test]
fn string_length_is_a_sanitiser() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(is_sanitiser(registry.facts(), "string", &["length", "$x"]));
}

/// A call shape that hands back attacker-derived text is not a sanitiser,
/// even though the command's usual result is an int.
/// `regexp -inline` returns substrings *of the tainted input*, and
/// `regsub` without a `varName` the substituted string; treating either as
/// a fixed numeric result laundered the taint out of the flow.
#[test]
fn per_form_results_that_carry_text_are_not_sanitisers() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(
        is_sanitiser(registry.facts(), "regexp", &["{a}", "$x"]),
        "a bare regexp really does return a 0/1 match flag"
    );
    assert!(!is_sanitiser(
        registry.facts(),
        "regexp",
        &["-inline", "{a}", "$x"]
    ));
    assert!(!is_sanitiser(
        registry.facts(),
        "lsearch",
        &["-inline", "$l", "a"]
    ));
    assert!(!is_sanitiser(
        registry.facts(),
        "regsub",
        &["-all", "a", "$x", "b"]
    ));
    assert!(
        is_sanitiser(registry.facts(), "regsub", &["-all", "a", "$x", "b", "out"]),
        "the varName form really does return a replacement count"
    );
}

/// `encoding convertfrom` is now driven by a `Traits::TAINT_SOURCE`
/// flag on the matched `SubCommand` — no command-name pattern.
#[test]
fn encoding_convertfrom_is_a_taint_source() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(is_taint_source(
        registry.facts(),
        "encoding",
        &["convertfrom", "utf-8", "$bytes"],
        None,
    ));
}

/// Other `encoding` subcommands stay clean — proves the new
/// dispatch is per-subcommand and does not over-match.
#[test]
fn encoding_system_is_not_a_taint_source() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(!is_taint_source(
        registry.facts(),
        "encoding",
        &["system"],
        None,
    ));
}

/// `exec` suppresses T100 on a `SHELL_ATOM` value,
/// `eval`/`uplevel` on `LIST_CANONICAL`.
#[test]
fn sink_safe_colours_are_populated() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert_eq!(
        taint_sink_safe_colour(registry.facts(), "exec"),
        Some(TaintColour::SHELL_ATOM)
    );
    assert_eq!(
        taint_sink_safe_colour(registry.facts(), "eval"),
        Some(TaintColour::LIST_CANONICAL)
    );
    assert_eq!(
        taint_sink_safe_colour(registry.facts(), "uplevel"),
        Some(TaintColour::LIST_CANONICAL)
    );
}

/// `puts` is a T101 output sink; `socket` /
/// `http::geturl` are network sinks; `interp` carries the T105
/// interp-eval subcommands.
#[test]
fn sink_classification_is_populated() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let puts = classify_taint_sinks(registry.facts(), "puts", None, None);
    assert_eq!(puts.output_sink, Some("T101"));
    assert!(!puts.output_sink_is_subcommand_qualified);

    let socket = classify_taint_sinks(registry.facts(), "socket", None, None);
    assert!(socket.is_network_sink);

    let geturl = classify_taint_sinks(registry.facts(), "http::geturl", None, None);
    assert!(geturl.is_network_sink);
    assert_eq!(
        registry.get("http::geturl").unwrap().credential_options,
        &["-headers"]
    );

    let interp = classify_taint_sinks(registry.facts(), "interp", Some("eval"), None);
    assert_eq!(interp.interp_eval_subcommands, &["eval", "invokehidden"]);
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

#[test]
fn switch_integer_coerces_the_subject_and_inline_patterns_on_tcl91() {
    crate::install_surfaces();
    let v91 = Some("tcl9.1");
    assert_eq!(switch_coerced(v91, &["-integer", "$x", "1 a"]), [1]);
    assert_eq!(switch_coerced(v91, &["-int", "--", "$x", "1 a"]), [2]);
    // Inline form: the patterns are read as integers too, bodies are not.
    assert_eq!(
        switch_coerced(v91, &["-integer", "--", "$x", "$p", "a", "default", "b"]),
        [2, 3, 5]
    );
    // An unknown surface widens rather than hides the hazard.
    assert_eq!(switch_coerced(None, &["-integer", "$x", "1 a"]), [1]);
}

#[test]
fn switch_without_a_live_integer_option_coerces_nothing() {
    crate::install_surfaces();
    let v91 = Some("tcl9.1");
    // String modes compare text.
    assert_eq!(switch_coerced(v91, &["-glob", "$x", "1 a"]).len(), 0);
    assert_eq!(switch_coerced(v91, &["$x", "1 a"]).len(), 0);
    // `-i` is ambiguous between `-indexvar` and `-integer` on 9.1.
    assert_eq!(switch_coerced(v91, &["-i", "$x", "1 a"]).len(), 0);
    // C reserves the last two words: `-integer` here is the subject.
    assert_eq!(switch_coerced(v91, &["-integer", "1 a"]).len(), 0);
    assert_eq!(switch_coerced(v91, &["--", "-integer", "1 a"]).len(), 0);
    // An option's value is not an option: this is a regexp switch.
    assert_eq!(
        switch_coerced(
            v91,
            &["-matchvar", "-integer", "-regexp", "--", "$x", "1 a"]
        )
        .len(),
        0
    );
    // C rejects these before reading any operand.
    for args in [
        &["-integer", "-regexp", "$x", "1 a"][..],
        &["-integer", "-nocase", "$x", "1 a"][..],
    ] {
        assert!(switch_coerced(v91, args).is_empty(), "{args:?}");
    }
    // Before 9.1 the option does not exist, so the call fails instead.
    for release in ["tcl8.6", "tcl9.0"] {
        assert!(
            switch_coerced(Some(release), &["-integer", "$x", "1 a"]).is_empty(),
            "{release}"
        );
    }
}
