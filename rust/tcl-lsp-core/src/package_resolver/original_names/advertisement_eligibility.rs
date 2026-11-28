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

//! Negative-only static registration eligibility before full package analysis.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_lexer::{ExecutablePart, LexerConfig, NativeWord, SourceImage, Span, WordKind};
use tcl_names::word::SignatureSourceNameKey;
use tcl_registry::model::binding::PackageTransition;
use tcl_registry::state_transition::CommandBindingTransition;
use tcl_registry::{InvocationWord, InvocationWords, StateTransition};

/// A false answer excludes only this consumer's static advertisement shape.
/// It supplies no package inventory, original name, execution or analysis.
/// Uncertain source ownership and captured bindings keep the full path.
pub(super) fn may_advertise(content: &str, version: tcl_dialect::TclVersion) -> bool {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let config = LexerConfig::for_file_grammar(dialect.lexer_grammar);
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name())
        .expect("C loader release");
    // Those directives modify the full analyser's supplied source context.
    // This narrower entry does not reconstruct that modified owner.
    let (commands, expressions) =
        tcl_compiler::analyser::utils::document_stub_declarations(content, None, profile.name);
    if !commands.is_empty()
        || !expressions.is_empty()
        || !tcl_compiler::analyser::utils::parse_supports_directives(content).is_empty()
        || !tcl_compiler::analyser::utils::parse_provides_directives(content).is_empty()
    {
        return true;
    }
    let Some(vectors) = original_vectors(content, config) else {
        return true;
    };
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    let generation = crate::context_for_dialect_profile(profile);
    let loader_context =
        Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(profile, profile, loader_context, config);
    let mut queries = 64 * 1024;
    vectors
        .iter()
        .any(|original| vector_may_advertise(&input, original, version, &mut queries))
}

fn vector_may_advertise(
    input: &ResolvedAnalysisInput,
    original: &[NativeWord],
    version: tcl_dialect::TclVersion,
    remaining_queries: &mut usize,
) -> bool {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let policy = dialect
        .authored_name_policy()
        .expect("C loader naming recipe");
    let config = input.lexer_config();
    let context = input.context_registry();
    let registry = context.commands();
    let keys = super::package_entry_word_keys(original, config, policy);
    let Some(head_key) = keys.first().and_then(Option::as_ref) else {
        return false;
    };
    let Some(head) = head_key.display() else {
        return true;
    };
    let arguments = super::package_entry_invocation_arguments(&keys);
    // Nominal metadata can only preserve full analysis, including prefix
    // aliases whose baked version is not a written invocation operand.
    if registry
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal(head), &arguments)
                .with_dialect(dialect),
            dialect.authoring_query(),
        )
        .resolved()
        .is_some_and(|schema| {
            schema.state_transitions().facts().iter().any(|fact| {
                matches!(
                    fact.transition,
                    StateTransition::CommandBinding(CommandBindingTransition::Alias { .. })
                )
            })
        })
    {
        return true;
    }
    if !keys
        .iter()
        .skip(1)
        .flatten()
        .filter_map(SignatureSourceNameKey::display)
        .any(|word| tcl_dialect::validate_version_for(word, version))
    {
        return false;
    }
    // The full consumer accepts only a Registry-backed canonical target.
    // Quantify the complete roster; no source lookup or nominal selection is
    // inferred when every possible target rejects the required output shape.
    for command in registry.command_names() {
        if *remaining_queries == 0 {
            return true;
        }
        *remaining_queries -= 1;
        let outcome = registry.resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal(command), &arguments)
                .with_dialect(dialect),
            dialect.authoring_query(),
        );
        let Some(schema) = outcome.resolved() else {
            continue;
        };
        if schema.state_transitions().facts().iter().any(|fact| {
            let StateTransition::Package(PackageTransition::Ifneeded {
                package,
                version: advertised,
                script: Some(script),
                script_provided: true,
            }) = &fact.transition
            else {
                return false;
            };
            super::package_entry_name_input(&keys, package).is_some()
                && super::package_entry_advertised_version(&keys, advertised, version).is_some()
                && super::package_entry_loader_word(original, script).is_some()
        }) {
            return true;
        }
    }
    false
}

/// Inspect a superset of contiguous source script regions. Data is deliberately
/// included; a false positive only preserves full analysis. Original words and
/// the complete source image/configuration remain the shared lexer's owners.
fn original_vectors(content: &str, config: LexerConfig) -> Option<Vec<Vec<NativeWord>>> {
    const MAX_SOURCE_BYTES: usize = 256 * 1024;
    const MAX_REGIONS: usize = 4096;
    const MAX_DEPTH: u32 = 32;
    if content.len() > MAX_SOURCE_BYTES {
        return None;
    }
    let image = SourceImage::document(content);
    let length = u32::try_from(image.len()).ok()?;
    let mut queue = VecDeque::from([(Span::new(0, length), 0)]);
    let mut visited = BTreeSet::new();
    let mut remaining_bytes = 4 * MAX_SOURCE_BYTES;
    let mut vectors = Vec::new();
    while let Some((region, depth)) = queue.pop_front() {
        if depth > MAX_DEPTH || visited.len() >= MAX_REGIONS {
            return None;
        }
        if !visited.insert((region.start(), region.end())) {
            continue;
        }
        remaining_bytes = remaining_bytes.checked_sub(region.as_range().len())?;
        let plan = tcl_lexer::native_script_words_in(image.clone(), region, config).ok()?;
        if plan.fatal_tail.is_some() {
            return None;
        }
        for command in plan.commands {
            for word in &command.words {
                if word.group().expand || word.image() != &image || word.config() != config {
                    return None;
                }
                for part in word.executable_parts().all_parts() {
                    match part.part {
                        ExecutablePart::Command { body } => queue.push_back((body, depth + 1)),
                        ExecutablePart::ParseError(_) => return None,
                        _ => {}
                    }
                }
                if matches!(word.group().kind, WordKind::Braced | WordKind::Quoted) {
                    let body = word.content_span().ok()?;
                    // Cooked/materialised script bytes have a separate owner.
                    // This negative survey never substitutes them for source.
                    if tcl_syntax::word_rules::original_static_word_source_bytes(word)?.as_slice()
                        != image.bytes().get(body.as_range())?
                    {
                        return None;
                    }
                    queue.push_back((body, depth + 1));
                }
            }
            vectors.push(command.words);
        }
    }
    Some(vectors)
}
