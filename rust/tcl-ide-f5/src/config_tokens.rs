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

//! Tokens for BIG-IP configuration and APL documents.

use crate::irules_tokens::IRULES_TOKEN_CONTRIBUTORS;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_dialect::DialectProfile;
use tcl_ide_model::positions::LspRange;
use tcl_ide_tokens::SemanticTokens;
use tcl_ide_tokens::semantic_tokens::TokenHighlighter;
use tcl_ide_tokens::semantic_tokens::projection::{SemanticTokenProjection, TokenKind};
use tcl_registry::facts::FactView;
use tcl_registry::model::ingress::profile_for_dialect;

/// A host supplies structure-only analysis of each embedded Tcl region.
pub type EmbeddedTokenAnalysis = fn(&str, &'static DialectProfile, FactView<'_>) -> AnalysisResult;

/// Compute semantic tokens for an **APL** (iApp presentation) document.
///
/// APL is not Tcl — it is a declarative form-description grammar — so it does
/// not go through the Tcl segmenter at all.  Running the Tcl tokeniser over it
/// (which is what happens today for any document the server does not route
/// here) treats each braced block as one literal word and emits whole *lines*
/// as `String` tokens, actively mis-colouring the file.
///
/// The caller decides a document is APL with the server's `is_apl_source`
/// (language id `tcl-apl`, or a `*.apl` / `presentation` basename) — the
/// dialect string cannot be used for this, because `tcl-apl` and the Tcl
/// `tcl-iapp` *implementation* files both resolve to the `f5-iapps` dialect.
#[must_use]
pub fn apl_full(
    source: &str,
    registry: FactView<'_>,
    analyse: EmbeddedTokenAnalysis,
) -> SemanticTokens {
    apl_entries(source, registry, analyse).finish(None)
}

/// [`apl_full`] restricted to `range`, for viewport (`semanticTokens/range`)
/// requests.  The viewport filter uses a half-open range.
#[must_use]
pub fn apl_range(
    source: &str,
    range: LspRange,
    registry: FactView<'_>,
    analyse: EmbeddedTokenAnalysis,
) -> SemanticTokens {
    apl_entries(source, registry, analyse).finish(Some(range))
}

/// Compute semantic tokens for a **BIG-IP config** document (`bigip.conf`,
/// `.scf`).
///
/// Like APL (see [`apl_full`]), BIG-IP config text is not Tcl: it is a
/// brace-delimited declarative config.  The Tcl tokeniser reads each stanza
/// body as one literal braced word and emits whole *lines* as `String` tokens
/// — 272 of `samples/bigip/bigip.conf`'s 302 tokens are exactly that, which
/// mis-colours the file rather than merely under-colouring it.
///
/// The caller decides a document is BIG-IP config with the server's
/// `is_bigip_conf_name` / the `f5-bigip` dialect.
#[must_use]
pub fn bigip_conf_full(
    source: &str,
    registry: FactView<'_>,
    analyse: EmbeddedTokenAnalysis,
) -> SemanticTokens {
    bigip_conf_entries(source, registry, analyse).finish(None)
}

/// [`bigip_conf_full`] restricted to `range`.
#[must_use]
pub fn bigip_conf_range(
    source: &str,
    range: LspRange,
    registry: FactView<'_>,
    analyse: EmbeddedTokenAnalysis,
) -> SemanticTokens {
    bigip_conf_entries(source, registry, analyse).finish(Some(range))
}

/// Map the BIG-IP config lexer's tokens onto legend entries, and walk each
/// embedded iRule body as **Tcl**.
///
/// A `ltm rule /Common/x { … }` stanza's body is iRules code sitting inside a
/// config file.  Read as config it is nonsense — `when` / `if` / `switch`
/// become config *property keys* and `[HTTP::uri]` is not tokenised at all —
/// so the config lexer leaves those spans empty and they are re-walked here with
/// the iRules registry.  `registry` must therefore be the **iRules** one.
fn bigip_conf_entries<'a>(
    source: &'a str,
    registry: FactView<'_>,
    analyse: EmbeddedTokenAnalysis,
) -> SemanticTokenProjection<'a> {
    use bigip_conf::conf_tokens::BigipTokenKind as B;

    let mut entries = SemanticTokenProjection::with_highlighter(
        source,
        TokenHighlighter::new(IRULES_TOKEN_CONTRIBUTORS),
    );

    // The Tcl regions are the bodies the shared rule parser recognises, ended
    // by the iRules brace grammar — not the config lexer's colour brackets,
    // which an escaped `\}` in the iRule would truncate.
    for rule in bigip_conf::rule_extract::find_embedded_rules(source) {
        let (bstart, bend) = (rule.body_start_offset, rule.body_end_offset);
        let Some(body) = source.get(bstart..bend) else {
            continue;
        };
        let analysis = analyse(body, profile_for_dialect("f5-irules"), registry);
        if entries.push_script(bstart..bend, &analysis).is_none() {
            continue;
        }
        // The same BIG-IP object-reference overlay a standalone `.irul` gets —
        // so `pool /Common/api_pool` inside a config's rule body reads as an
        // `object`, exactly as it would in its own file.  Spans come back
        // relative to the body, so shift them onto the document; the overlay
        // itself replaces the generic `string` the walk produced.
        for span in tcl_irules::object_ref_spans(body, registry) {
            let Some(start) = u32::try_from(bstart)
                .ok()
                .and_then(|base| base.checked_add(span.start()))
            else {
                continue;
            };
            let Some(end) = start.checked_add(span.len()) else {
                continue;
            };
            let _ = entries.push_object(tcl_lexer::Span::new(start, end));
        }
    }
    for t in bigip_conf::conf_tokens::tokenise_bigip_conf(source) {
        let kind = match t.kind {
            // BIG-IP-specific types.
            B::Partition => TokenKind::Partition,
            B::Pool => TokenKind::Pool,
            B::Monitor => TokenKind::Monitor,
            B::Profile => TokenKind::Profile,
            B::Vlan => TokenKind::Vlan,
            B::Interface => TokenKind::BigipInterface,
            B::IpAddress => TokenKind::IpAddress,
            B::Port => TokenKind::Port,
            B::RouteDomain => TokenKind::RouteDomain,
            B::Fqdn => TokenKind::Fqdn,
            B::Username => TokenKind::Username,
            B::Encrypted => TokenKind::Encrypted,
            B::Object => TokenKind::Object,
            // Shared primitives reuse the standard types.
            B::Comment => TokenKind::Comment,
            B::Keyword => TokenKind::Keyword,
            B::Property => TokenKind::OptionValue,
            B::Str => TokenKind::String,
            B::Escape => TokenKind::Escape,
            B::Number => TokenKind::Number,
        };
        let _ = entries.push_span(t.start as usize..t.end as usize, kind);
    }
    entries
}

/// Map the APL lexer's tokens onto legend entries, and walk each embedded Tcl
/// `[ … ]` region as Tcl.
///
/// APL embeds Tcl in bracket expressions, and the KCS feature doc is explicit
/// that they receive full Tcl highlighting.  The APL lexer leaves those spans
/// empty; they are re-walked here.
fn apl_entries<'a>(
    source: &'a str,
    registry: FactView<'_>,
    analyse: EmbeddedTokenAnalysis,
) -> SemanticTokenProjection<'a> {
    use bigip_conf::apl::AplTokenKind as A;

    let mut entries = SemanticTokenProjection::with_highlighter(
        source,
        TokenHighlighter::new(IRULES_TOKEN_CONTRIBUTORS),
    );

    for (bstart, bend) in bigip_conf::apl::embedded_tcl_regions(source) {
        let span = bstart as usize..bend as usize;
        if let Some(body) = source.get(span.clone()) {
            let analysis = analyse(body, profile_for_dialect("f5-iapps"), registry);
            let _ = entries.push_script(span, &analysis);
        }
    }
    for t in bigip_conf::apl::tokenise_apl(source) {
        let kind = match t.kind {
            // APL-specific types.
            A::SectionKw => TokenKind::AplSection,
            A::FieldType => TokenKind::AplFieldType,
            A::Attribute => TokenKind::AplAttribute,
            A::SectionName => TokenKind::AplSectionName,
            A::FieldName => TokenKind::AplFieldName,
            A::Define => TokenKind::AplDefine,
            A::DefineName => TokenKind::AplDefineName,
            A::Directive => TokenKind::AplDirective,
            A::Optional => TokenKind::AplOptional,
            A::Validator => TokenKind::AplValidator,
            // Shared primitives reuse the standard types, so a theme that
            // styles Tcl strings/comments styles APL's the same way.
            A::Comment => TokenKind::Comment,
            A::Str => TokenKind::String,
            A::Number => TokenKind::Number,
            A::Variable => TokenKind::Variable,
            A::Operator => TokenKind::Operator,
            A::Escape => TokenKind::Escape,
        };
        let _ = entries.push_span(t.start as usize..t.end as usize, kind);
    }
    entries
}
