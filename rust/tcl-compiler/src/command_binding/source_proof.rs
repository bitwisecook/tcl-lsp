// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook/tcl-lsp>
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

use std::collections::{BTreeMap, BTreeSet};

use tcl_lexer::{LexerConfig, TokenType};
use tcl_registry::{CommandRegistry, Traits, hooks::LoweringHookId};

use crate::ir::Module;
use crate::naming::normalise_qualified_name;
use crate::segmenter::SegmentedCommand;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Declaration {
    pub(super) head: String,
    pub(super) name: String,
    body: String,
}

pub(super) type ProvenSources = BTreeMap<String, Vec<Declaration>>;

/// Certify introductory libraries in a closed fragment of the workspace
/// program. The child declares procedures and runs no other code while
/// loading. The parent declares its procedures before calling any of them.
/// Neither file may use a command that can change the table, run an unknown
/// body or install a callback. This also keeps any later child procedure
/// invocation from invalidating the binding proof at another procedure entry.
pub(super) fn certify(module: &Module, registry: &CommandRegistry) -> ProvenSources {
    if module.source_binding_files.is_empty() || !module.declared_frame_effects.is_empty() {
        return BTreeMap::new();
    }
    let Some(parent) = commands(&module.source, registry) else {
        return BTreeMap::new();
    };
    let Some((first, rest)) = parent.split_first() else {
        return BTreeMap::new();
    };
    let [path] = first.args() else {
        return BTreeMap::new();
    };
    if !has_static_head(first)
        || first.single_token_word.get(1) != Some(&true)
        || crate::naming::is_dynamic_word(path)
    {
        return BTreeMap::new();
    }
    let Some(text) = module.source_binding_files.get(path) else {
        return BTreeMap::new();
    };
    prove_declarations(rest, text, registry)
        .map_or_default(|declarations| BTreeMap::from([(path.clone(), declarations)]))
}

fn prove_declarations(
    rest: &[SegmentedCommand],
    child: &str,
    registry: &CommandRegistry,
) -> Option<Vec<Declaration>> {
    let parent_declarations: Vec<_> = rest
        .iter()
        .map_while(|command| declaration(command, registry))
        .collect();
    let declarations: Vec<_> = commands(child, registry)?
        .iter()
        .map(|command| declaration(command, registry))
        .collect::<Option<_>>()?;
    let mut definitions = parent_declarations.iter().chain(&declarations);
    let names: BTreeSet<_> = definitions
        .clone()
        .map(|decl| unrooted_head(&decl.name))
        .collect();
    let bodies_preserve_bindings = definitions.all(|decl| {
        commands(&decl.body, registry).is_some_and(|body| {
            body.iter()
                .all(|command| stable_call(command, &names, registry))
        })
    });
    let calls_preserve_bindings = rest[parent_declarations.len()..]
        .iter()
        .all(|command| stable_call(command, &names, registry));
    (bodies_preserve_bindings && calls_preserve_bindings).then_some(declarations)
}

fn commands(text: &str, registry: &CommandRegistry) -> Option<Vec<SegmentedCommand>> {
    if !text
        .bytes()
        .all(|byte| matches!(byte, b'\t' | b'\r' | b'\n' | 0x20..=0x7e))
        || text.contains('\\')
    {
        return None;
    }
    let text = tcl_lexer::normalise_lone_cr(text);
    let config = LexerConfig::for_profile(registry.profile());
    if crate::lowering::first_fatal_parse_error_with_config(&text, config).is_some() {
        return None;
    }
    Some(crate::segmenter::segment_commands_with_offset_and_config(
        &text, 0, config,
    ))
}

fn declaration(command: &SegmentedCommand, registry: &CommandRegistry) -> Option<Declaration> {
    let [name, formals, body] = command.args() else {
        return None;
    };
    let [head_token, name_token, formals_token, body_token] = command.argv.as_slice() else {
        return None;
    };
    if !has_static_head(command)
        || head_token.kind != TokenType::Esc
        || name_token.kind != TokenType::Esc
        || formals_token.kind != TokenType::Str
        || body_token.kind != TokenType::Str
        || name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        || registry.get(name).is_some()
    {
        return None;
    }
    let args: Vec<_> = command.args().iter().map(String::as_str).collect();
    let resolved = registry.resolve_call(command.name(), &args, registry.own_surface_query())?;
    if resolved.lowering_hook != Some(LoweringHookId::Proc)
        || !resolved.spec.traits.contains(Traits::DEFERS_BODY)
    {
        return None;
    }
    tcl_syntax::formal_params::parse_formal_parameters(formals).ok()?;
    Some(Declaration {
        head: command.name().to_owned(),
        name: normalise_qualified_name(name),
        body: body.clone(),
    })
}

fn has_static_head(command: &SegmentedCommand) -> bool {
    !command.is_partial
        && command.expand_word.is_none()
        && command.single_token_word.first().copied() == Some(true)
        && !crate::naming::is_dynamic_word(command.name())
}

fn stable_call(
    command: &SegmentedCommand,
    declarations: &BTreeSet<&str>,
    registry: &CommandRegistry,
) -> bool {
    has_static_head(command)
        && command.args().iter().all(|word| !word.contains('['))
        && (declarations.contains(unrooted_head(command.name()))
            || registry
                .get(command.name())
                .is_some_and(|spec| spec.traits.contains(Traits::PRESERVES_COMMAND_BINDINGS)))
}

/// Remove a single global prefix without changing the command spelling.
/// A trailing separator denotes the empty command in that namespace.
fn unrooted_head(head: &str) -> &str {
    head.strip_prefix("::").unwrap_or(head)
}
