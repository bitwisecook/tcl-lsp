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

//! What the code around a piece of a script does with its variables.

use std::collections::BTreeSet;

use tcl_compiler::dynamic_names::written_command_barrier;
use tcl_compiler::segmenter::SegmentedCommand;
use tcl_lexer::TokenType;
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tcl_syntax::word_rules::WordValueRules;

use super::{FrameWalk, command_span_offsets, frame_traits, variable_reference_spans};

/// `name` without its array index, and that index.
pub(super) fn base_name(name: &str) -> (&str, Option<&str>) {
    match name.split_once('(') {
        Some((base, index)) if index.ends_with(')') => (base, Some(&index[..index.len() - 1])),
        _ => (name, None),
    }
}

/// The last part of a name with namespaces.
fn local_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// Everything in `text` that can be a name.
pub(super) fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .map(ToOwned::to_owned)
}

/// Whether `word` can be the name of a variable as it stands.
pub(super) fn is_plain_word(word: &str) -> bool {
    !word.is_empty()
        && !word.starts_with('-')
        && !word.contains(|c: char| c.is_whitespace() || matches!(c, '$' | '[' | '"' | '{' | '\\'))
}

/// The variable frame a script of a command runs in.
enum RegionFrame {
    /// That of the command. A loop, or `time`, can run the script again.
    Same { repeats: bool },
    /// Another one: a new one, a namespace, or one of other code.
    Other { in_namespace: bool, borrowed: bool },
}

/// A script of a command that contains an offset.
pub(super) struct ContainingRegion {
    pub(super) region: (u32, u32),
    frame: RegionFrame,
    command_start: u32,
}

/// The innermost region of `search` containing `offset`.
pub(super) fn containing_region(
    source: &str,
    walk: &FrameWalk,
    search: (u32, u32),
    offset: u32,
) -> Option<ContainingRegion> {
    let text = source.get(search.0 as usize..search.1 as usize)?;
    for command in walk.segment(text, search.0) {
        if command.name().is_empty() {
            continue;
        }
        if let Some(region) =
            region_containing(&walk.frame_shifted_regions(source, &command), offset)
        {
            let traits = frame_traits(&command, walk.nesting);
            let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let own_frame = Traits::DECLARES_NAMESPACE
                .union(Traits::DEFINES_PROCEDURE)
                .union(Traits::BODY_RUNS_IN_OWN_FRAME);
            return Some(ContainingRegion {
                region,
                frame: RegionFrame::Other {
                    in_namespace: traits.contains(Traits::DECLARES_NAMESPACE),
                    borrowed: !traits.intersects(own_frame)
                        && walk
                            .nesting
                            .arg_indices_for_role(command.name(), &args, ArgRole::LambdaLiteral)
                            .is_empty(),
                },
                command_start: command.span.start(),
            });
        }
        if let Some(region) = region_containing(&walk.same_frame_regions(source, &command), offset)
        {
            return Some(ContainingRegion {
                region,
                frame: RegionFrame::Same {
                    repeats: frame_traits(&command, walk.nesting)
                        .intersects(Traits::HAS_LOOP_BODY.union(Traits::DYNAMIC_EVAL_BODY)),
                },
                command_start: command.span.start(),
            });
        }
    }
    None
}

/// The first of `regions` that contains `offset`.
fn region_containing(regions: &[(usize, usize)], offset: u32) -> Option<(u32, u32)> {
    regions.iter().copied().find_map(|(start, end)| {
        let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end)) else {
            return None;
        };
        (offset >= start && offset < end).then_some((start, end))
    })
}

/// The variable frame a selection runs in.
pub(super) struct Frame {
    /// The script that opened the frame, or the whole document.
    pub(super) script: (u32, u32),
    /// The scripts between that one and the selection.
    pub(super) enclosing: Vec<(u32, u32)>,
    /// Where the command that opened the frame starts.
    opened_at: Option<u32>,
    /// Whether the frame is a namespace.
    in_namespace: bool,
    /// Whether the script runs in the frame of other code: `after 1 {…}` in
    /// the global one, `uplevel 1 {…}` in the caller's.
    pub(super) borrowed: bool,
    /// Whether a loop between the frame and the selection can run it again.
    pub(super) repeats: bool,
}

impl Frame {
    /// The frame around `offset`.
    pub(super) fn around(source: &str, walk: &FrameWalk, offset: u32) -> Self {
        let mut frame = Self {
            script: (0, u32::try_from(source.len()).unwrap_or(u32::MAX)),
            enclosing: Vec::new(),
            opened_at: None,
            in_namespace: false,
            borrowed: false,
            repeats: false,
        };
        let mut search = frame.script;
        let mut depth = 0;
        while !crate::references::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            let Some(found) = containing_region(source, walk, search, offset) else {
                break;
            };
            // Every step has to narrow the window, or a region that reports
            // itself would spin here.
            if found.region.0 <= search.0 && found.region.1 >= search.1 {
                break;
            }
            match found.frame {
                RegionFrame::Other {
                    in_namespace,
                    borrowed,
                } => {
                    frame.script = found.region;
                    frame.enclosing.clear();
                    frame.opened_at = Some(found.command_start);
                    frame.in_namespace = in_namespace;
                    frame.borrowed = borrowed;
                    frame.repeats = false;
                }
                RegionFrame::Same { repeats } => {
                    frame.enclosing.push(found.region);
                    frame.repeats |= repeats;
                }
            }
            search = found.region;
            depth += 1;
        }
        frame
    }

    /// Whether this is the global frame, where a deferred script runs too.
    pub(super) fn is_global(&self) -> bool {
        self.opened_at.is_none()
    }

    /// The ranges that can still observe what the selection writes.
    ///
    /// Each enclosing same-frame body counts in full rather than only after the
    /// selection, because such a body can run again and read on its next pass
    /// what this one assigned.
    pub(super) fn observers(&self, block: (u32, u32)) -> Vec<(u32, u32)> {
        let mut ranges = vec![(block.1, self.script.1)];
        ranges.extend(self.enclosing.iter().map(|(start, _)| (*start, block.0)));
        ranges
    }
}

/// The names the code around the selection uses.
#[derive(Default)]
pub(super) struct Surroundings {
    /// Every name the rest of the frame mentions, its parameters included.
    pub(super) known: BTreeSet<String>,
    /// The names that the rest of the frame reads, with a `$` or by name.
    pub(super) referenced: BTreeSet<String>,
    /// Names that the rest of the frame certainly makes variables: parameters,
    /// and what a command of the registry sets.
    pub(super) bound: BTreeSet<String>,
    /// Names that stand as words of their own elsewhere, so that a command may
    /// reach the variable without a `$`.
    pub(super) shared: BTreeSet<String>,
    /// Names that reach a variable outside the frame, or that code outside the
    /// frame reaches.
    pub(super) linked: BTreeSet<String>,
    /// The words of every `uplevel` of the document, which may run here.
    pub(super) shifted: BTreeSet<String>,
    /// Whether the rest of the frame uses a variable that the text doesn't
    /// name: `set $n 1`, `dict with d {}`, `catch $script`.
    pub(super) unnamed: bool,
}

impl Surroundings {
    pub(super) fn of(
        source: &str,
        walk: &FrameWalk,
        registry: &CommandRegistry,
        frame: &Frame,
        block: (u32, u32),
    ) -> Self {
        let mut out = Self::default();
        let slice = |start: u32, end: u32| source.get(start as usize..end as usize).unwrap_or("");
        for text in [
            slice(frame.script.0, block.0),
            slice(block.1, frame.script.1),
        ] {
            for (name, _, _) in variable_reference_spans(text, walk.config) {
                out.referenced.insert(base_name(&name).0.to_owned());
            }
        }
        out.known.extend(out.referenced.iter().cloned());
        if let Some(opened_at) = frame.opened_at {
            out.bound.extend(
                slice(opened_at, frame.script.0)
                    .split(|c: char| c.is_whitespace() || matches!(c, '{' | '}' | '"'))
                    .filter(|word| !word.is_empty())
                    .map(ToOwned::to_owned),
            );
            out.known.extend(out.bound.iter().cloned());
        }
        if frame.opened_at.is_none() || frame.in_namespace {
            let end = u32::try_from(source.len()).unwrap_or(u32::MAX);
            for text in [slice(0, block.0), slice(block.1, end)] {
                out.add_qualified(text, frame.in_namespace);
            }
        }
        let rules = WordValueRules::from_config(&walk.config);
        let mut commands = Vec::new();
        for command in walk.segment(slice(frame.script.0, frame.script.1), frame.script.0) {
            if command.name().is_empty() {
                continue;
            }
            walk.nested_same_frame_commands(source, &command, &mut commands);
            commands.push(command);
        }
        for command in &commands {
            if (block.0..block.1).contains(&command.span.start()) {
                continue;
            }
            out.add_command(command, registry, rules);
            for name in escaped_references(command, registry, walk.config) {
                out.known.insert(name.clone());
                out.referenced.insert(name.clone());
                out.shared.insert(name);
            }
            out.add_links_within(source, walk, registry, command, 0);
            out.unnamed |=
                !written_command_barrier(command, registry, walk.config, frame.is_global())
                    .is_clear()
                    || runs_built_script(command, registry);
        }
        out.add_shifted(source, walk, registry, (0, source.len()), 0);
        out
    }

    fn add_command(
        &mut self,
        command: &SegmentedCommand,
        registry: &CommandRegistry,
        rules: WordValueRules,
    ) {
        let head = command.name();
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let written = written_arguments(registry, head, &args);
        for index in registry.arg_indices_for_role(head, &args, ArgRole::LoopVarList) {
            let names = args.get(index).and_then(|word| rules.split_list(word).ok());
            for name in names.into_iter().flatten() {
                self.bound.insert(name.to_string());
                self.known.insert(name.into_owned());
            }
        }
        self.referenced.extend(
            registry
                .arg_indices_for_role(head, &args, ArgRole::VarRead)
                .into_iter()
                .filter_map(|index| args.get(index))
                .map(|name| base_name(name).0.to_owned()),
        );
        let params = registry.arg_indices_for_role(head, &args, ArgRole::ParamList);
        let links = registry.is_frame_sensitive(head);
        for (index, word) in args.iter().enumerate() {
            let name = base_name(word).0;
            if !is_plain_word(name) || params.contains(&index) {
                continue;
            }
            self.known.insert(name.to_owned());
            if written.contains(&index) {
                self.bound.insert(name.to_owned());
            }
            if links {
                // `variable ns::n` links the local name `n`.
                let local = local_name(name).to_owned();
                self.bound.insert(local.clone());
                self.known.insert(local.clone());
                self.shared.insert(local.clone());
                self.linked.extend([local, name.to_owned()]);
            }
            if links || !written.contains(&index) {
                self.shared.insert(name.to_owned());
            }
        }
    }

    /// The names that procedures defined by `command` link to.
    fn add_links_within(
        &mut self,
        source: &str,
        walk: &FrameWalk,
        registry: &CommandRegistry,
        command: &SegmentedCommand,
        depth: u32,
    ) {
        if crate::references::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            return;
        }
        let in_namespace = frame_traits(command, registry).contains(Traits::DECLARES_NAMESPACE);
        for (start, end) in walk.frame_shifted_regions(source, command) {
            let (Some(text), Ok(from)) = (source.get(start..end), u32::try_from(start)) else {
                continue;
            };
            for inner in walk.segment(text, from) {
                let mut nested = Vec::new();
                walk.nested_same_frame_commands(source, &inner, &mut nested);
                nested.push(inner);
                for it in &nested {
                    // An unset name in a namespace is the global one.
                    if in_namespace {
                        self.linked.extend(role_named_variables(it, registry));
                    }
                    if registry.is_frame_sensitive(it.name()) {
                        self.linked.extend(
                            it.args()
                                .iter()
                                .map(|word| base_name(word).0)
                                .filter(|word| is_plain_word(word))
                                .map(|word| local_name(word).to_owned()),
                        );
                    }
                    self.add_links_within(source, walk, registry, it, depth + 1);
                }
            }
        }
    }

    /// The words of the commands in `region` that run a script in the frame of
    /// a caller.
    fn add_shifted(
        &mut self,
        source: &str,
        walk: &FrameWalk,
        registry: &CommandRegistry,
        region: (usize, usize),
        depth: u32,
    ) {
        let (Some(text), Ok(from)) = (source.get(region.0..region.1), u32::try_from(region.0))
        else {
            return;
        };
        if crate::references::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            return;
        }
        for command in walk.segment(text, from) {
            if frame_traits(&command, registry).contains(Traits::EVALUATES_IN_SHIFTED_FRAME) {
                let (start, end) = command_span_offsets(source, &command);
                let text = source.get(start as usize..end as usize);
                self.shifted.extend(words_of(text.unwrap_or_default()));
                continue;
            }
            for inner in walk
                .same_frame_regions(source, &command)
                .into_iter()
                .chain(walk.frame_shifted_regions(source, &command))
            {
                self.add_shifted(source, walk, registry, inner, depth + 1);
            }
        }
    }

    /// The names that `text` spells with a namespace: any for the variable of a
    /// namespace, and only `::name` for a global.
    fn add_qualified(&mut self, text: &str, in_namespace: bool) {
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        for (at, _) in text.match_indices("::") {
            if !in_namespace && text[..at].ends_with(|c: char| is_name(c) || c == ':') {
                continue;
            }
            let rest = &text[at + 2..];
            let end = rest.find(|c: char| !is_name(c)).unwrap_or(rest.len());
            if end > 0 && !rest[end..].starts_with("::") {
                self.linked.insert(rest[..end].to_owned());
            }
        }
    }
}

/// The variables of `\$name` references that `command` substitutes itself:
/// `expr \$x*2` gets the text `$x*2`.
pub(super) fn escaped_references(
    command: &SegmentedCommand,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> Vec<String> {
    if !command.args().iter().any(|word| word.contains("\\$")) {
        return Vec::new();
    }
    let head = command.name();
    let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
    let mut indices = registry.arg_indices_for_role(head, &args, ArgRole::Expr);
    indices.extend(registry.arg_indices_for_role(head, &args, ArgRole::Body));
    let all = registry
        .substitutions_performed(head, &args)
        .is_some_and(|kinds| kinds.variables);
    args.iter()
        .zip(command.arg_tokens())
        .enumerate()
        .filter(|(index, (_, token))| {
            token.kind != TokenType::Str && (all || indices.contains(index))
        })
        .flat_map(|(_, (word, _))| variable_reference_spans(&word.replace("\\$", "$"), config))
        .map(|(name, _, _)| base_name(&name).0.to_owned())
        .collect()
}

/// Whether `command` runs a script in this frame that is put together at run
/// time: `catch $s`, `switch $k [list x $s]`.
pub(super) fn runs_built_script(command: &SegmentedCommand, registry: &CommandRegistry) -> bool {
    let head = command.name();
    let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
    let in_braces = |index: usize| {
        command
            .arg_tokens()
            .get(index)
            .is_some_and(|token| token.kind == TokenType::Str)
    };
    registry
        .plain_body_arg_indices(head, &args)
        .into_iter()
        .any(|index| {
            !in_braces(index)
                && args
                    .get(index)
                    .is_some_and(|word| word.contains(['$', '[']))
        })
        || registry.case_clauses_are_computed(head, &args, in_braces)
}

/// The variable names `command` names through a registry `VarRead` /
/// `VarWrite` role — a use that carries no `$`, so the `$name` scan misses it.
pub(super) fn role_named_variables(
    command: &SegmentedCommand,
    registry: &CommandRegistry,
) -> Vec<String> {
    let head = command.name();
    let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
    registry
        .arg_indices_for_role(head, &args, ArgRole::VarRead)
        .into_iter()
        .chain(written_arguments(registry, head, &args))
        .filter_map(|index| args.get(index))
        .map(|name| base_name(name).0.to_owned())
        .collect()
}

/// The arguments that name a variable `head` writes, the captures of a case
/// list (`switch -matchvar m`) among them.
pub(super) fn written_arguments(
    registry: &CommandRegistry,
    head: &str,
    args: &[&str],
) -> Vec<usize> {
    let mut out: Vec<usize> = registry
        .arg_indices_for_role(head, args, ArgRole::VarWrite)
        .into_iter()
        .collect();
    out.extend(
        registry
            .case_action_bindings(head, args)
            .unwrap_or_default(),
    );
    out
}
