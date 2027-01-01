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

//! Extract into proc — move a run of commands into a new proc and call it.
//!
//! # The problem a line-based extraction cannot solve
//!
//! A `proc` gets its own variable frame.  Anything the moved code *assigns*
//! therefore stops being the caller's variable and becomes a private local
//! that disappears when the proc returns.  Extracting the middle two lines of
//!
//! ```tcl
//! set x 0
//! set x 1
//! puts $x
//! puts "after=$x"
//! ```
//!
//! into `proc extracted_proc {x} { set x 1; puts $x }` prints `after=0`, not
//! `after=1`: the write moved into the proc's own `x`.
//!
//! Passing the variable in as a parameter is exactly what causes this.  A
//! parameter is a *copy*; the caller never sees it change.
//!
//! # What this transform does instead
//!
//! It classifies every variable the selection touches, using the registry's
//! own `ArgRole::VarWrite` / `ArgRole::VarRead` / `ArgRole::LoopVarList`
//! roles plus the `$name` references in the text — never a keyword list.  The
//! classification runs over the selection's whole **statement tree**, not just
//! its top-level commands: `foreach n {1 2 3} {set total …}` writes `total`
//! from inside the loop body, and a top-level-only reading of it hands back a
//! proc that silently drops the assignment.  Which nested words are part of
//! that tree is [`crate::references::nested_dispatch_regions`]'s answer — the
//! same-frame walker Find-References uses — so a `proc` body or an
//! `apply` lambda inside the selection, which opens a frame of its own, stays
//! out of it.  The three outcomes are:
//!
//! * **only its value is read** → an ordinary value parameter.  A copy is
//!   correct here, because nothing writes it back.
//! * **the variable itself counts** → passed *by name* and re-bound in the
//!   proc with `upvar 1`.  That is a variable written here and used again
//!   after the selection or by the next round of a loop, linked elsewhere
//!   (`global`, `upvar`, `::name`) or named as a plain word there; one whose
//!   old value a command keeps
//!   (`incr`, `dict set`, `unset`); an array; a word an unknown command may
//!   take as a name; and `args`.
//! * **written, and used by nobody else** → a genuine local.  It becomes a proc
//!   local, which is better than the status quo: the variable no longer
//!   leaks into the caller at all.
//!
//! The generated proc is placed immediately **before** the enclosing
//! top-level command rather than at line 0, so it lands after the file's
//! `package require` / `namespace` prologue, and its name is made unique
//! against the workspace's symbols.
//!
//! # What it refuses, and why
//!
//! | Refused | Because |
//! |---|---|
//! | The selection does not cover whole commands | Half a command is not a program; splicing the remainder into a call changes the parse. |
//! | The selection contains a frame-sensitive command (`return`, `break`, `continue`, `upvar`, `uplevel`, `global`, `variable`, `info level`, …), or runs a script in a frame of its own that observes the frames above it (`apply {{} {info level}}`) | Those act on the *call frame*. `return` would return from the new proc instead of the caller; `break` would escape a loop that is no longer around it; `upvar 1` would alias one frame too far. Membership is the registry's own frame-sensitivity union. |
//! | A written variable's name is computed (`set $n 1`) or is an array element (`set a(x) 1`) | Which variable is written is a run-time fact, and an array element is not a place a scalar `upvar` protocol can carry. |
//! | Any command head in the selection is computed (`$cmd …`, `{*}$words`) | Its argument roles — and therefore which variables it reads and writes — are unknown. |
//! | A script or a `subst` template is put together at run time (`catch "set $n 1"`) | Its variables are unknown. |
//! | The selection sits inside a namespace or class definition body | The extracted proc would be created in a different namespace from the one the moved code ran in, silently changing what its unqualified calls and variables resolve to. |
//!
//! Every refusal carries a plain-English reason, surfaced as the code
//! action's LSP `disabled.reason` so the editor greys the entry out and
//! explains itself.

mod body_text;
mod selection_use;

use std::collections::BTreeSet;

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::dynamic_names::written_command_barrier;
use tcl_compiler::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_compiler::signature_scan::arity::is_variadic_formal_name;
use tcl_registry::{CommandRegistry, Traits};

use tcl_lexer::LexerConfig;

use self::body_text::ValueWords;
use self::selection_use::{SelectionUse, SelectionWalk};
use super::frame_use::{
    ContainingRegion, Frame, Surroundings, base_name, containing_region, role_named_variables,
};
use super::{RefactorEdit, Refactoring, command_span_offsets};
use crate::code_actions::{ActionCommand, ActionKind};

/// The base name the generated proc gets before collision-avoidance.
const BASE_NAME: &str = "extracted_proc";

/// How far the collision-avoidance suffix search runs — see
/// [`unique_proc_name`].
const MAX_NAME_SUFFIX: u32 = 1000;

/// Extract the commands covered by `selection` into a new proc.
///
/// Returns `None` when the selection covers no command at all — there is
/// nothing to offer.  Returns a [`Refactoring`] with `disabled` set when a
/// run of commands *is* selected but cannot be extracted without changing
/// behaviour.
#[must_use]
pub fn extract_proc(
    source: &str,
    selection: (u32, u32),
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
) -> Option<Refactoring> {
    let (sel_start, sel_end) = selection;
    if sel_end <= sel_start {
        return None;
    }
    // The document's own lexing grammar — `analysis.dialect` carries the
    // name the host analysed this document under (issue: dialect-drift).
    let config =
        LexerConfig::from_grammar(crate::environment_for_dialect(&analysis.dialect).grammar());
    let scope = enclosing_scope(source, sel_start, &super::FrameWalk::new(source, analysis));
    let scope_text = source.get(scope.start as usize..scope.end as usize)?;
    let commands: Vec<SegmentedCommand> =
        segment_commands_with_offset_and_config(scope_text, scope.start, config)
            .into_iter()
            .filter(|command| !command.name().is_empty())
            .collect();
    let selected: Vec<&SegmentedCommand> = commands
        .iter()
        .filter(|command| {
            let (start, end) = command_span_offsets(source, command);
            start >= sel_start && end <= sel_end
        })
        .collect();
    if selected.is_empty() {
        return None;
    }
    let title = "Extract selection into proc".to_string();
    match plan_extraction(source, &selected, scope, analysis, registry, config) {
        Ok(plan) => Some(Refactoring {
            title,
            edits: plan.edits,
            kind: ActionKind::RefactorExtract,
            data_group: None,
            disabled: None,
        }),
        Err(reason) => Some(Refactoring {
            title,
            edits: Vec::new(),
            kind: ActionKind::RefactorExtract,
            data_group: None,
            disabled: Some(reason),
        }),
    }
}

/// The command-and-rename payload the code-action layer attaches after
/// applying an extraction's edits.
///
/// Exposed separately from [`Refactoring`] because the post-extract rename is
/// an editor *command*, not an edit: the generated name is a placeholder the
/// user is expected to replace immediately.
#[must_use]
pub fn extract_proc_rename_command(
    refactoring: &Refactoring,
    source: &str,
) -> Option<ActionCommand> {
    if refactoring.disabled.is_some() {
        return None;
    }
    let definition = refactoring.edits.iter().min_by_key(|edit| edit.start)?;
    let name_offset = definition.new_text.find("proc ")? + "proc ".len();
    let name_end = definition.new_text[name_offset..]
        .find(char::is_whitespace)
        .map(|len| name_offset + len)?;
    // The definition is inserted at `definition.start`; the name sits on the
    // definition's first line, whose column is the name's offset within the
    // inserted text (the insertion always begins at a line start).
    let line = source[..definition.start as usize]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count();
    Some(ActionCommand {
        command: "tclLsp.renameSymbolAtPosition".to_string(),
        args: vec![
            u32::try_from(line).unwrap_or(0),
            u32::try_from(name_offset).unwrap_or(0),
            u32::try_from(name_end).unwrap_or(0),
        ],
        string_args: Vec::new(),
    })
}

/// The byte range of the innermost script region containing `offset`.
#[derive(Clone, Copy)]
struct Scope {
    start: u32,
    end: u32,
}

/// A successful extraction: the definition insertion plus the call that
/// replaces the selection.
struct Plan {
    edits: Vec<RefactorEdit>,
}

/// The variables the new procedure is given.
#[derive(Default)]
struct Parameters {
    /// Passed as `$name`.
    by_value: Vec<String>,
    /// Passed as the name, and linked with `upvar`.
    by_name: Vec<String>,
}

impl Parameters {
    fn choose(
        uses: &SelectionUse,
        around: &Surroundings,
        used_after: &BTreeSet<String>,
        repeats: bool,
    ) -> Self {
        let inputs = uses.inputs();
        let mut by_name = BTreeSet::new();
        for name in &uses.written {
            if used_after.contains(name)
                || around.unnamed
                || around.shifted.contains(name)
                || uses.deferred.contains(name)
                || around.shared.contains(name)
                || around.linked.contains(name)
            {
                by_name.insert(name.clone());
            }
        }
        for name in uses.outer_cells() {
            if repeats || around.known.contains(name) || !uses.written.contains(name) {
                by_name.insert(name.to_owned());
            }
        }
        by_name.extend(uses.handed_over.intersection(&around.known).cloned());
        if uses.calls_unknown {
            let in_scripts = uses.script_words.union(&around.shifted);
            by_name.extend(
                in_scripts
                    .filter(|word| {
                        around.referenced.contains(*word) || around.bound.contains(*word)
                    })
                    .cloned(),
            );
        }
        let writes_link = |name: &str| {
            uses.written
                .iter()
                .any(|it| it != name && around.linked.contains(it))
        };
        for name in &inputs {
            // An unknown command can change a global that the selection reads
            // later, `args` as a last parameter collects a list, and after
            // `upvar 0 $n b` a write to `b` can change any variable. Two linked
            // names can be one variable. The next round of a loop reads what
            // this one set.
            if is_variadic_formal_name(name)
                || (repeats && uses.written.contains(*name))
                || uses.deferred.contains(*name)
                || (uses.calls_unknown && around.linked.contains(*name))
                || (around.unnamed && !uses.written.is_empty())
                || (around.linked.contains(*name) && writes_link(name))
            {
                by_name.insert((*name).to_owned());
            }
        }
        // Text that may be data (`mcset de key {… "%1$s"}`) is no reason to ask
        // for a value which may not exist; a name does no harm.
        let possible: BTreeSet<&str> = uses
            .possible_inputs()
            .into_iter()
            .filter(|name| around.known.contains(*name))
            .collect();
        let unsure = possible
            .iter()
            .filter(|name| !around.bound.contains(**name));
        by_name.extend(unsure.map(|name| (*name).to_owned()));
        // A variable that only the selection knows is set by the selection.
        let given = |name: &&str| !uses.written.contains(*name) || around.known.contains(*name);
        let by_value: BTreeSet<&str> = inputs
            .into_iter()
            .filter(given)
            .chain(possible)
            .filter(|name| !by_name.contains(*name))
            .collect();
        Self {
            by_value: by_value.into_iter().map(ToOwned::to_owned).collect(),
            by_name: by_name.into_iter().collect(),
        }
    }

    /// The parameter for each entry of [`Self::by_name`].
    fn cell_names(&self) -> Vec<String> {
        self.by_name
            .iter()
            .map(|var| {
                let mut name = format!("{var}Name");
                while self.by_value.contains(&name) || self.by_name.contains(&name) {
                    name.push('_');
                }
                name
            })
            .collect()
    }
}

/// Build the extraction, or the reason it cannot be built.
fn plan_extraction(
    source: &str,
    selected: &[&SegmentedCommand],
    scope: Scope,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Result<Plan, String> {
    reject_enclosing_definition_body(source, scope, registry, config)?;
    // The document's own `${…}` close rule — a brace-bearing name read by
    // the wrong release's rule produces a proc built for a variable that
    // does not exist.
    let config = super::lexer_config(analysis);
    let walk = super::FrameWalk::new(source, analysis);
    reject_frame_sensitive_selection(source, selected, registry, &walk)?;
    // The selection's own byte range, snapped to the commands it covers.
    let block = (
        command_span_offsets(source, selected[0]).0,
        command_span_offsets(source, selected[selected.len() - 1]).1,
    );
    let mut reader = SelectionWalk {
        source,
        registry,
        walk: &walk,
        analysis,
        word_rules: tcl_syntax::word_rules::WordValueRules::from_config(&walk.config),
        uses: SelectionUse::default(),
    };
    let mut values = ValueWords {
        source,
        registry,
        walk: &walk,
        spans: Vec::new(),
    };
    for command in selected {
        reader.visit(command, block.1, 0)?;
        values.collect(command, 0);
    }
    let frame = Frame::around(source, &walk, block.0);
    if frame.borrowed {
        let written = reader.uses.written.iter().cloned();
        reader.uses.deferred.extend(written);
    } else if !frame.is_global() {
        reader.uses.deferred.clear();
    }
    let around = Surroundings::of(source, &walk, registry, &frame, block);
    let used_after = names_used_in(source, &walk, registry, &frame.observers(block));
    let params = Parameters::choose(&reader.uses, &around, &used_after, frame.repeats);

    let namespace = enclosing_procedure_namespace(analysis, block.0);
    let name = unique_proc_name(analysis, registry, namespace);
    let body = values.indented(block, &line_indent_at(source, block.0));
    if !tcl_compiler::brace_edit::fits_in_braces(&body) {
        return Err("a brace in the selection has no partner, so the selection \
                    cannot be the body of a `proc`"
            .to_string());
    }
    let definition = render_definition(&format!("{namespace}{name}"), &params, &body);
    let call = render_call(&name, &params);

    // Place the definition immediately before the enclosing *top-level*
    // command, so it lands after the file's `package require` / `namespace`
    // prologue rather than at line 0 — and, when the selection is inside a
    // proc, before that proc rather than inside it.
    let insert_at = top_level_command_start(source, block.0, config);
    Ok(Plan {
        edits: vec![
            RefactorEdit {
                start: insert_at,
                end: insert_at,
                new_text: definition,
            },
            RefactorEdit {
                start: block.0,
                end: block.1,
                new_text: call,
            },
        ],
    })
}

/// `start..end` with every range in `holes` cut out of it.
fn outside_holes(start: u32, end: u32, holes: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut cuts: Vec<(u32, u32)> = holes
        .iter()
        .copied()
        .filter(|(from, to)| *to > start && *from < end && from < to)
        .collect();
    cuts.sort_unstable();
    let mut slices = Vec::new();
    let mut cursor = start;
    for (from, to) in cuts {
        if from > cursor {
            slices.push((cursor, from.min(end)));
        }
        cursor = cursor.max(to);
        if cursor >= end {
            break;
        }
    }
    if cursor < end {
        slices.push((cursor, end));
    }
    slices
}

/// Refuse a selection containing a command that acts on the call frame.
///
/// Membership comes from [`CommandRegistry::is_frame_sensitive`] — the
/// registry's union of block terminators, control transfers, scope aliases,
/// and barriers — and from [`super::reaches_frame`] for every command the
/// selection runs in its frame, nested ones included, so `info level` in a
/// bracket counts too.  This names no command.  Every member changes meaning
/// when a `proc` boundary is introduced between it and its frame: `return`
/// would return from the new proc rather than the caller, `break` would
/// escape a loop that is no longer enclosing it, and `upvar 1` would alias
/// the caller's caller.
fn reject_frame_sensitive_selection(
    source: &str,
    selected: &[&SegmentedCommand],
    registry: &CommandRegistry,
    walk: &super::FrameWalk,
) -> Result<(), String> {
    let mut nested = Vec::new();
    for command in selected {
        nested.clear();
        walk.nested_same_frame_commands(source, command, &mut nested);
        for inner in std::iter::once(*command).chain(&nested) {
            if written_command_barrier(inner, registry, walk.config, false).writes {
                return Err(format!(
                    "the selection's '{}' sets variables whose names are \
                     computed at run time, so the extraction cannot tell which \
                     to carry back",
                    inner.name()
                ));
            }
            if super::reaches_frame(inner, registry) {
                return Err(format!(
                    "the selection calls '{}', which acts on the call frame — \
                     putting a `proc` boundary between it and that frame would \
                     change what it observes or binds against",
                    inner.name()
                ));
            }
            if super::joins_substituting_expression(inner, registry) {
                return Err(format!(
                    "the selection's '{}' joins several words into one expression \
                     with a command substitution, which cannot be checked for what \
                     it does to the call frame",
                    inner.name()
                ));
            }
        }
        if let Some(head) = walk.frame_reach_in_shifted_script(source, command) {
            return Err(format!(
                "the selection runs a script in a frame of its own that calls \
                 '{head}', which observes the frames above it — a `proc` boundary \
                 would add one"
            ));
        }
        let (start, end) = command_span_offsets(source, command);
        let text = source.get(start as usize..end as usize).unwrap_or("");
        for word in text.split(|c: char| !(c.is_alphanumeric() || c == ':' || c == '_')) {
            if registry.is_frame_sensitive(word) {
                return Err(format!(
                    "the selection uses '{word}', which acts on the call frame — \
                     putting a `proc` boundary between it and that frame would \
                     change what it returns from, breaks out of, or binds against"
                ));
            }
        }
    }
    Ok(())
}

/// Refuse a selection nested inside a namespace or class definition body.
///
/// The extracted proc would be created in a different namespace from the one
/// the moved code ran in, so its unqualified command calls and `variable`
/// references would silently resolve elsewhere.  Both tests are registry
/// data: [`Traits::DECLARES_NAMESPACE`] for `namespace eval` and its kin, and
/// a spec's `definition_body` grammar for a class/type definer's body.
fn reject_enclosing_definition_body(
    source: &str,
    scope: Scope,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Result<(), String> {
    if scope.start == 0 {
        return Ok(());
    }
    // Walk the top-level commands to find the one whose body the scope sits
    // in, then check what kind of body it is.
    for command in segment_commands_with_offset_and_config(source, 0, config) {
        let (start, end) = command_span_offsets(source, &command);
        if scope.start < start || scope.end > end {
            continue;
        }
        let head = command.name();
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let traits = registry.call_traits(head, &args);
        if traits.contains(Traits::DECLARES_NAMESPACE) {
            return Err(format!(
                "the selection is inside a '{head}' body — an extracted proc \
                 would be created in a different namespace, changing what its \
                 unqualified calls and variables resolve to"
            ));
        }
        if registry
            .get(head)
            .is_some_and(|spec| spec.definition_body.is_some())
        {
            return Err(format!(
                "the selection is inside a '{head}' class/type definition body, \
                 where a top-level `proc` is not the same thing as a member"
            ));
        }
    }
    Ok(())
}

/// The innermost script region containing `offset`, as a byte range.
///
/// Descends through the braced scripts of each command, the clauses of a
/// `switch` among them, so a selection inside a `proc` body, an `if` branch,
/// or a clause is read as part of that body rather than of the whole file.
fn enclosing_scope(source: &str, offset: u32, walk: &super::FrameWalk) -> Scope {
    let mut scope = Scope {
        start: 0,
        end: u32::try_from(source.len()).unwrap_or(u32::MAX),
    };
    let braced = |start: u32| {
        (start as usize)
            .checked_sub(1)
            .and_then(|at| source.as_bytes().get(at))
            == Some(&b'{')
    };
    while let Some(ContainingRegion {
        region: (start, end),
        ..
    }) = containing_region(source, walk, (scope.start, scope.end), offset)
    {
        if !braced(start) || (start <= scope.start && end >= scope.end) {
            break;
        }
        scope = Scope { start, end };
    }
    scope
}

/// The byte offset of the line start of the outermost top-level command
/// containing `offset` — where the extracted definition is inserted.
fn top_level_command_start(source: &str, offset: u32, config: LexerConfig) -> u32 {
    let spans: Vec<(u32, u32)> = segment_commands_with_offset_and_config(source, 0, config)
        .iter()
        .map(|command| command_span_offsets(source, command))
        .collect();
    let mut at = offset;
    loop {
        // A line can start inside a command that ends on it.
        let Some((start, _)) = spans.iter().find(|(start, end)| *start < at && at < *end) else {
            let line = line_start_of(source, at);
            if line == at
                || !spans
                    .iter()
                    .any(|(start, end)| *start < line && line < *end)
            {
                return above_comment(source, line);
            }
            at = line;
            continue;
        };
        at = *start;
    }
}

/// Where the comment that ends right above `line` starts, or `line` itself.
///
/// The comment belongs to the command below it.
fn above_comment(source: &str, line: u32) -> u32 {
    let mut start = line as usize;
    while let Some(above) = source[..start].strip_suffix('\n') {
        let begin = above.rfind('\n').map_or(0, |at| at + 1);
        if !above[begin..].trim_start().starts_with('#') {
            break;
        }
        start = begin;
    }
    // A line that ends with a backslash continues on the next one.
    if source[..start]
        .trim_end_matches(['\r', '\n'])
        .ends_with('\\')
    {
        return line;
    }
    u32::try_from(start).unwrap_or(line)
}

/// The byte offset of the start of the line containing `offset`.
fn line_start_of(source: &str, offset: u32) -> u32 {
    let index = (offset as usize).min(source.len());
    u32::try_from(source[..index].rfind('\n').map_or(0, |at| at + 1)).unwrap_or(0)
}

/// The leading whitespace of the line containing `offset`.
fn line_indent_at(source: &str, offset: u32) -> String {
    let start = line_start_of(source, offset) as usize;
    source[start..]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// Render the generated proc definition.
///
/// A by-name parameter is spelled `<var>Name` and immediately re-bound with
/// `upvar 1`, so the moved code keeps writing to the caller's variable under
/// its original spelling and the body needs no rewriting at all.
fn render_definition(name: &str, params: &Parameters, block: &str) -> String {
    use std::fmt::Write as _;
    let cells: Vec<String> = params.cell_names();
    let mut body = String::new();
    for (var, cell) in params.by_name.iter().zip(&cells) {
        // The `$<var>Name` read is a *reference* and needs the brace form for a
        // non-bare name; the `upvar` target is a plain word, so it needs list
        // quoting instead (a name may carry an unbalanced brace — on 8.x
        // `${a{b}` names `a{b`).
        let _ = writeln!(body, "    upvar 1 {} {}", var_ref(cell), word(var));
    }
    body.push_str(block);
    // The parameter list is a Tcl *list*, so each name goes in as a properly
    // quoted element rather than raw text.
    // Each element is a list itself, `name ?default?`, so `sp ace` needs two
    // levels of quoting.
    let formals = params.by_value.iter().chain(&cells).map(|name| {
        let quoted = name.is_empty()
            || name.starts_with(['{', '"'])
            || name.contains(|c: char| c.is_whitespace() || c == '\\');
        if quoted { word(name) } else { name.clone() }
    });
    let param_list = tcl_syntax::list::join_list(formals);
    format!("proc {name} {{{param_list}}} {{\n{body}}}\n\n")
}

/// A `$` reference to `name`, braced unless the name can be written bare.
///
/// `${…}` is the spelling that survives every name this repository's scanners
/// can produce, on both release rules: the 9.x scanner ends the name at the
/// *matching* `}`, so `${a{b}c}` reads `a{b}c`, and the 8.x scanner ends it at
/// the first `}`, so `${a{b}` reads `a{b}`'s 8.x form `a{b`. Emitting the bare
/// `$a{b}c` instead would parse as `$a` followed by literal text on **both**
/// releases — the same mistake the minifier made.
fn var_ref(name: &str) -> String {
    if tcl_syntax::naming::is_bare_var_name(name) {
        format!("${name}")
    } else {
        format!("${{{name}}}")
    }
}

/// `name` as a single command word, list-quoted when it cannot stand raw.
fn word(name: &str) -> String {
    tcl_syntax::list::join_list(std::iter::once(name))
}

/// Render the call that replaces the selection.
///
/// A by-value parameter is passed as `$var`; a by-name one is passed as the
/// *name* itself, which is what `upvar` in the proc binds against.
fn render_call(name: &str, params: &Parameters) -> String {
    let mut words = vec![name.to_string()];
    words.extend(params.by_value.iter().map(|var| var_ref(var)));
    words.extend(params.by_name.iter().map(|var| word(var)));
    words.join(" ")
}

/// A proc name not already taken by a workspace symbol or a registry command.
///
/// The generated name is a placeholder the user renames straight away, but it
/// must not *shadow* something in the meantime: defining `proc lsort {…}` by
/// accident would silently replace the builtin for the rest of the file.
///
/// The comparison is against each proc's **qualified** name, not its simple
/// one.  The generated definition is written in `namespace`, the root unless
/// the selection is in a procedure of another one, so for the root the name it
/// would occupy is `::<candidate>` — a `::app::extracted_proc` in some other
/// namespace is a different command and is no reason to pick a different
/// placeholder.  (A namespace-blind `proc_def.name == candidate` scan is also
/// the drift class `cargo xtask resolution-drift` flags.)
fn unique_proc_name(
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    namespace: &str,
) -> String {
    let taken = |candidate: &str| {
        let qualified = if namespace.is_empty() {
            format!("::{candidate}")
        } else {
            format!("{namespace}{candidate}")
        };
        registry.get(candidate).is_some()
            || analysis
                .all_procs
                .values()
                .any(|proc_def| proc_def.qualified_name == qualified)
    };
    if !taken(BASE_NAME) {
        return BASE_NAME.to_string();
    }
    // Bounded rather than open-ended: the suffix search is over a placeholder
    // the user renames immediately, so a file already holding this many
    // `extracted_proc_N` procs needs a person to choose a name, not a longer
    // search.  Falling back to the base name keeps the refactoring available;
    // the rename that follows resolves the collision.
    (2..=MAX_NAME_SUFFIX)
        .map(|suffix| format!("{BASE_NAME}_{suffix}"))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| BASE_NAME.to_string())
}

/// Every variable the scripts in `ranges` read or name.
fn names_used_in(
    source: &str,
    walk: &super::FrameWalk,
    registry: &CommandRegistry,
    ranges: &[(u32, u32)],
) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    let mut nested = Vec::new();
    for (start, end) in ranges {
        let text = source
            .get(*start as usize..*end as usize)
            .unwrap_or_default();
        used.extend(variable_references(text, walk.config));
        // Segmented at its real offset so the same-frame walk below can
        // address nested bodies in `source`'s own coordinates.
        for command in walk.segment(text, *start) {
            if command.name().is_empty() {
                continue;
            }
            used.extend(role_named_variables(&command, registry));
            // `if {$ok} {incr total}` carries no `$total` for the text scan to
            // find, so a name in a nested body has to count as well.
            nested.clear();
            walk.nested_same_frame_commands(source, &command, &mut nested);
            for inner in &nested {
                used.extend(role_named_variables(inner, registry));
            }
        }
    }
    used
}

/// The namespace of the procedure around `offset`, ending in `::`, or nothing
/// for the root.
///
/// `proc ::app::run {} {…}` resolves the commands of its body in `::app`, so
/// the extracted procedure has to live there too.
fn enclosing_procedure_namespace(analysis: &AnalysisResult, offset: u32) -> &str {
    analysis
        .all_procs
        .values()
        .filter(|it| it.body_span.start() <= offset && offset < it.body_span.end())
        .min_by_key(|it| it.body_span.end() - it.body_span.start())
        .and_then(|it| it.qualified_name.strip_suffix(it.name.as_str()))
        .filter(|namespace| *namespace != "::" && namespace.ends_with("::"))
        .unwrap_or("")
}

/// Distinct `$name` / `${name}` references in `text`, array elements
/// reduced to the array's own name.
///
/// `config` is the document's grammar: the captured-variable set
/// decides the generated proc's parameter list and its call-site arguments,
/// so reading a brace-bearing name by the wrong release's rule emits a proc
/// built for a variable that does not exist.
fn variable_references(text: &str, config: tcl_lexer::LexerConfig) -> BTreeSet<String> {
    super::variable_reference_spans(text, config)
        .into_iter()
        .map(|(name, _, _)| base_name(&name).0.to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    /// Run the transform over the byte range of `needle` in `src`.
    fn at(src: &str, needle: &str) -> Option<Refactoring> {
        at_dialect(src, needle, "tcl9.0")
    }

    /// [`at`] against a document analysed under a named release — the
    /// `${…}` close rule is release-dependent.
    fn at_dialect(src: &str, needle: &str, dialect: &str) -> Option<Refactoring> {
        let registry = super::super::test_registry();
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(src, dialect).clone();
        let start = u32::try_from(src.find(needle).expect("needle in source")).unwrap();
        let end = start + u32::try_from(needle.len()).unwrap();
        extract_proc(src, (start, end), &analysis, &registry)
    }

    /// The rewritten document, or the refusal reason.
    fn outcome(src: &str, needle: &str) -> Result<String, String> {
        let refactoring = at(src, needle).expect("a selection to extract");
        match &refactoring.disabled {
            Some(reason) => Err(reason.clone()),
            None => Ok(refactoring.apply(src)),
        }
    }

    /// A frame-reaching subcommand in a bracket, or a bracket that only a
    /// joined expression forms, moves into the new proc's frame.
    ///
    /// Oracle (tclsh 8.4–9.1): each selection prints 1 in `p`, and 2 once it
    /// runs in a proc that `p` calls.
    #[test]
    fn extract_proc_refuses_frame_introspection_in_brackets_and_joined_expressions() {
        for (selection, why) in [
            ("puts [info level]", "acts on the call frame"),
            ("puts [expr {[info level]}]", "acts on the call frame"),
            ("puts [expr {[info} {level]}]", "joins several words"),
            ("puts [expr 0 + {[info level]}]", "joins several words"),
        ] {
            let src = format!("proc p {{}} {{\n    {selection}\n}}\np\n");
            let reason = outcome(&src, selection).unwrap_err();
            assert!(reason.contains(why), "{selection}: {reason}");
        }
    }

    /// #3170. Oracle (tclsh 8.5–9.1): the lambda prints 2 in `p`, and 3 once
    /// it runs in a proc that `p` calls.
    #[test]
    fn extract_proc_refuses_frame_introspection_in_a_script_with_its_own_frame() {
        for selection in [
            "puts [apply {{} {info level}}]",
            "puts [namespace eval ::ns {info level}]",
        ] {
            let src = format!("proc p {{}} {{\n    {selection}\n}}\np\n");
            let reason = outcome(&src, selection).unwrap_err();
            assert!(reason.contains("frames above it"), "{selection}: {reason}");
        }
        let selection = "puts [apply {{} {string length hi}}]";
        let src = format!("proc p {{}} {{\n    {selection}\n}}\np\n");
        assert_eq!(outcome(&src, selection).err(), None);
    }

    /// The rewritten document, checked against the program it has to be.
    fn assert_extracts(src: &str, needle: &str, expected: &str) {
        assert_eq!(outcome(src, needle).as_deref(), Ok(expected), "{needle}");
    }

    /// Oracle (tclsh 8.6, 9.0): as for every expected program below, both
    /// programs print the same. `proc extracted_proc {a(k)}` is an error.
    #[test]
    fn tp_an_array_is_passed_by_name() {
        assert_extracts(
            "array set a {k 1}\nset i k\nputs $a($i)\n",
            "puts $a($i)",
            "array set a {k 1}\nset i k\nproc extracted_proc {i aName} {\n    upvar 1 $aName a\n    puts $a($i)\n}\n\nextracted_proc $i a\n",
        );
    }

    #[test]
    fn tp_a_variable_whose_old_value_counts_is_passed_by_name() {
        for (command, name) in [
            ("incr n", "n"),
            ("append n x", "n"),
            ("unset n", "n"),
            ("puts [info exists n]", "n"),
        ] {
            let src = format!("set {name} 1\n{command}\n");
            assert_extracts(
                &src,
                command,
                &format!(
                    "set n 1\nproc extracted_proc {{nName}} {{\n    upvar 1 $nName n\n    {command}\n}}\n\nextracted_proc n\n"
                ),
            );
        }
        // A variable that only the selection has stays its own.
        assert_extracts(
            "set n 1\nincr n\n",
            "set n 1\nincr n",
            "proc extracted_proc {} {\n    set n 1\n    incr n\n}\n\nextracted_proc\n",
        );
    }

    /// `other::p` lives in another file. Only the procedure that Tcl's lookup
    /// finds may say that a word is no variable name, and any of its
    /// definitions may say that it is one.
    #[test]
    fn tp_a_procedure_with_the_same_last_name_says_nothing_about_a_call() {
        let by_name = "proc extracted_proc {zName} {\n    upvar 1 $zName z\n    CALL z\n}\n\nextracted_proc z";
        let plain = "proc extracted_proc {} {\n    CALL z\n}\n\nextracted_proc";
        let harmless = "namespace eval mine {}\nproc mine::p {x} {puts $x}\n";
        let redefined = "proc p {n} {upvar 1 $n v; incr v}\n";
        for (procs, call, wanted) in [
            (harmless.to_owned(), "other::p", by_name),
            (harmless.to_owned(), "p", by_name),
            (harmless.to_owned(), "mine::p", plain),
            (
                format!("{redefined}proc p {{x}} {{puts $x}}\n"),
                "p",
                by_name,
            ),
        ] {
            assert_extracts(
                &format!("{procs}set z 1\n{call} z\nputs $z\n"),
                &format!("{call} z"),
                &format!(
                    "{procs}set z 1\n{}\nputs $z\n",
                    wanted.replace("CALL", call)
                ),
            );
        }
    }

    #[test]
    fn tp_a_qualified_name_is_no_parameter() {
        assert_extracts(
            "helper ::tree 1\nhelper ::tree 2\n",
            "helper ::tree 2",
            "helper ::tree 1\nproc extracted_proc {} {\n    helper ::tree 2\n}\n\nextracted_proc\n",
        );
    }

    /// A deferred script runs in the global frame, not in the new procedure.
    ///
    /// Oracle, all tclsh 8.4 to 9.1: with `v` local to it, `puts $v` prints 0.
    #[test]
    fn tp_a_global_that_a_deferred_script_sets_is_passed_by_name() {
        for selection in [
            "set v 0; after 1 {set v 1}; vwait v; puts $v",
            "set v 0; after 1 {set v 1}; vwait ::v; puts $v",
        ] {
            assert_extracts(
                &format!("{selection}\n"),
                selection,
                &format!(
                    "proc extracted_proc {{vName}} {{\n    upvar 1 $vName v\n    {selection}\n}}\n\nextracted_proc v\n"
                ),
            );
        }
    }

    /// Oracle, all tclsh 8.4 to 9.1: with `v` local to it, `vwait v` never ends.
    #[test]
    fn tp_a_write_in_a_script_for_another_frame_is_passed_by_name() {
        for script in ["after 1 {set v 1}\nvwait v\n", "uplevel 1 {set v 1}\n"] {
            let at = script.find("set").unwrap();
            assert_extracts(
                script,
                "set v 1",
                &format!(
                    "proc extracted_proc {{vName}} {{\n    upvar 1 $vName v\n    set v 1\n}}\n\n{}extracted_proc v{}",
                    &script[..at],
                    &script[at + 7..]
                ),
            );
        }
    }

    /// Oracle, tclsh 8.5 to 9.1: with `m` as a parameter, the call fails with
    /// `can't read "m": no such variable`.
    #[test]
    fn tp_a_switch_binds_its_captures_before_the_action() {
        let switch = "switch -regexp -matchvar m -- $x {a {puts $m}}";
        assert_extracts(
            &format!("set x abc\n{switch}\n"),
            switch,
            &format!(
                "set x abc\nproc extracted_proc {{x}} {{\n    {switch}\n}}\n\nextracted_proc $x\n"
            ),
        );
        assert_extracts(
            &format!("set x abc\n{switch}\nputs $m\n"),
            switch,
            &format!(
                "set x abc\nproc extracted_proc {{x mName}} {{\n    upvar 1 $mName m\n    {switch}\n}}\n\nextracted_proc $x m\nputs $m\n"
            ),
        );
    }

    #[test]
    fn tp_a_write_on_one_path_does_not_hide_the_value_from_outside() {
        assert_extracts(
            "proc f {x c} {\n    if {$c} {set x 1}\n    puts $x\n}\n",
            "if {$c} {set x 1}\n    puts $x",
            "proc extracted_proc {c x} {\n    if {$c} {set x 1}\n    puts $x\n}\n\nproc f {x c} {\n    extracted_proc $c $x\n}\n",
        );
    }

    /// A link to another frame, a name given to a procedure, and a global that
    /// a procedure uses all reach the variable without a `$`.
    #[test]
    fn tp_a_variable_that_other_code_reaches_is_passed_by_name() {
        assert_extracts(
            "proc f {} {\n    global g\n    set g 2\n}\n",
            "set g 2",
            "proc extracted_proc {gName} {\n    upvar 1 $gName g\n    set g 2\n}\n\nproc f {} {\n    global g\n    extracted_proc g\n}\n",
        );
        assert_extracts(
            "proc bump {n} {\n    upvar 1 $n v\n    incr v\n}\nset z 1\nbump z\nputs $z\n",
            "bump z",
            "proc bump {n} {\n    upvar 1 $n v\n    incr v\n}\nset z 1\nproc extracted_proc {zName} {\n    upvar 1 $zName z\n    bump z\n}\n\nextracted_proc z\nputs $z\n",
        );
        let shown = "proc show {} {\n    puts $::level\n}\n";
        assert_extracts(
            &format!("{shown}set level 3\nshow\n"),
            "set level 3",
            &format!(
                "{shown}proc extracted_proc {{levelName}} {{\n    upvar 1 $levelName level\n    set level 3\n}}\n\nextracted_proc level\nshow\n"
            ),
        );
    }

    /// `incr n` in a namespace without an `n` changes the global.
    #[test]
    fn tp_a_global_that_a_namespace_uses_is_passed_by_name() {
        let rest = "namespace eval q {\n    incr n\n}\nputs $::n\n";
        assert_extracts(
            &format!("set n 1\n{}", rest.replace("puts $::n\n", "")),
            "set n 1",
            &format!(
                "proc extracted_proc {{nName}} {{\n    upvar 1 $nName n\n    set n 1\n}}\n\nextracted_proc n\n{}",
                rest.replace("puts $::n\n", "")
            ),
        );
    }

    /// `args` as the last parameter would collect the list in a list.
    #[test]
    fn tp_args_is_passed_by_name() {
        assert_extracts(
            "proc f args {\n    puts [llength $args]\n}\n",
            "puts [llength $args]",
            "proc extracted_proc {argsName} {\n    upvar 1 $argsName args\n    puts [llength $args]\n}\n\nproc f args {\n    extracted_proc args\n}\n",
        );
    }

    #[test]
    fn tp_the_lines_of_a_value_keep_their_indentation() {
        assert_extracts(
            "proc f {} {\n    if {1} {\n        puts \"a\n        b\"\n    }\n}\n",
            "if {1} {\n        puts \"a\n        b\"\n    }",
            "proc extracted_proc {} {\n    if {1} {\n        puts \"a\n        b\"\n    }\n}\n\nproc f {} {\n    extracted_proc\n}\n",
        );
        assert_extracts(
            "set s {\n    a\n\tb\n}\nputs $s\n",
            "set s {\n    a\n\tb\n}",
            "proc extracted_proc {sName} {\n    upvar 1 $sName s\n    set s {\n    a\n\tb\n}\n}\n\nextracted_proc s\nputs $s\n",
        );
    }

    #[test]
    fn tp_an_escaped_dollar_or_a_comment_reads_nothing() {
        assert_extracts(
            "if {1} {\n    # $old\n    puts \"\\$5\"\n}\n",
            "if {1} {\n    # $old\n    puts \"\\$5\"\n}",
            "proc extracted_proc {} {\n    if {1} {\n        # $old\n        puts \"\\$5\"\n    }\n}\n\nextracted_proc\n",
        );
    }

    /// The commands of a clause are commands, and its patterns are not.
    #[test]
    fn tp_a_selection_in_a_switch_clause_is_a_script() {
        let src = "switch b {\n    a {\n        puts 1\n    }\n    b {\n        puts 2\n    }\n}\n";
        assert_extracts(
            src,
            "puts 2",
            &format!(
                "proc extracted_proc {{}} {{\n    puts 2\n}}\n\n{}",
                src.replace("puts 2", "extracted_proc")
            ),
        );
        assert!(at(src, "b {\n        puts 2\n    }").is_none());
    }

    /// The body of `::app::run` finds `helper` in `::app`.
    #[test]
    fn tp_the_new_procedure_lives_in_the_namespace_of_the_old_one() {
        let prefix = "namespace eval app {}\nproc app::helper {} {puts hi}\n";
        assert_extracts(
            &format!("{prefix}proc app::run {{}} {{\n    helper\n}}\n"),
            "    helper\n",
            &format!(
                "{prefix}proc ::app::extracted_proc {{}} {{\n    helper\n}}\n\nproc app::run {{}} {{\n    extracted_proc\n}}\n"
            ),
        );
    }

    /// A line can start inside the command before the one to extract.
    #[test]
    fn tp_the_definition_never_lands_inside_a_command() {
        assert_extracts(
            "set l {\n    a\n}; puts x\n",
            "puts x",
            "proc extracted_proc {} {\n    puts x\n}\n\nset l {\n    a\n}; extracted_proc\n",
        );
    }

    #[test]
    fn tp_a_comment_stays_with_its_command() {
        assert_extracts(
            "set a 1\n\n# Says b.\n#\nproc f {} {\n    puts b\n}\n",
            "puts b",
            "set a 1\n\nproc extracted_proc {} {\n    puts b\n}\n\n# Says b.\n#\nproc f {} {\n    extracted_proc\n}\n",
        );
    }

    #[test]
    fn fp_refuses_a_selection_that_does_not_fit_in_braces() {
        for command in ["puts \"{\"", "puts a ;# }\nputs b"] {
            let reason = outcome(&format!("{command}\n"), command).unwrap_err();
            assert!(reason.contains("brace"), "{command}: {reason}");
        }
    }

    #[test]
    fn fp_refuses_scripts_built_at_run_time() {
        for command in ["puts [subst $t]", "catch \"set z $t\"", "if {1} $t"] {
            let src = format!("set t {{$a}}\n{command}\n");
            let reason = outcome(&src, command).unwrap_err();
            assert!(reason.contains("run time"), "{command}: {reason}");
        }
    }

    // TP: a pure selection with live-ins and no live-outs.

    #[test]
    fn tp_extracts_a_read_only_selection_as_value_parameters() {
        let src = "set x 5\nputs $x\nputs done\n";
        let result = outcome(src, "puts $x").unwrap();
        assert!(
            result.contains("proc extracted_proc {x} {\n    puts $x\n}"),
            "{result}"
        );
        assert!(result.contains("extracted_proc $x"), "{result}");
    }

    /// The captured-variable set decides the generated proc's
    /// parameters and its call-site arguments, so a brace-bearing `${…}`
    /// name must be read by the **document's** release rule, not always the
    /// 8.x first-`}` one.
    ///
    /// Oracle: with `a{b}c` set to `NINE` and `a{b` set to `EIGHT`,
    /// `puts ${a{b}c}` prints `NINE` on tclsh 9.0.4 (one variable named
    /// `a{b}c`) and `EIGHTc}` on 8.6.16 (the name ends at the first `}` and
    /// `c}` is ordinary word text).
    ///
    /// Asserted on `variable_references` rather than through a whole
    /// extraction because the **segmenter**'s own `${…}` word span still
    /// truncates at the first `}` on a 9.x document (the compiled-word
    /// path), so the block boundary an end-to-end extraction computes is
    /// wrong for a reason unrelated to the captured-variable set.
    #[test]
    fn variable_references_read_braced_names_by_the_documents_release() {
        let text = "puts ${a{b}c}";
        // 9.x: brace depth, so the whole `a{b}c` is the name.
        let nine = variable_references(text, tcl_lexer::LexerConfig::for_dialect("tcl9.0"));
        assert_eq!(
            nine.iter().map(String::as_str).collect::<Vec<_>>(),
            vec!["a{b}c"]
        );
        // 8.x: the name ends at the first `}`.
        let eight = variable_references(text, tcl_lexer::LexerConfig::for_dialect("tcl8.6"));
        assert_eq!(
            eight.iter().map(String::as_str).collect::<Vec<_>>(),
            vec!["a{b"]
        );
    }

    /// An unterminated `${` names nothing — inventing a name for it would
    /// put that name into the generated proc's parameter list.
    #[test]
    fn variable_references_reject_an_unterminated_braced_name() {
        assert!(
            variable_references("puts ${abc", tcl_lexer::LexerConfig::for_dialect("tcl9.0"))
                .is_empty()
        );
        assert!(
            variable_references("puts ${abc", tcl_lexer::LexerConfig::for_dialect("tcl8.6"))
                .is_empty()
        );
    }

    /// The **plumb**: the style must come from the document's own dialect,
    /// not a constant. The reference sits inside a braced body so the whole
    /// command's span is balanced and the segmenter hands over the complete
    /// `${a{b}c}`.
    ///
    /// Oracle: `puts ${a{b}c}` reads the variable `a{b}c` on tclsh 9.0.4 and
    /// `a{b` on 8.6.16, so the two releases capture different names — and
    /// the generated proc's parameter list differs accordingly.
    #[test]
    fn the_documents_dialect_decides_the_captured_braced_name() {
        let src = "if {1} {puts ${a{b}c}}\nputs done\n";
        let nine = at_dialect(src, "if {1} {puts ${a{b}c}}", "tcl9.0")
            .expect("a selection")
            .apply(src);
        assert!(
            nine.contains("proc extracted_proc {a{b}c} {"),
            "9.x must capture the whole name: {nine}"
        );
        let eight = at_dialect(src, "if {1} {puts ${a{b}c}}", "tcl8.6")
            .expect("a selection")
            .apply(src);
        // `a{b` carries an unbalanced brace, so it reaches the parameter list
        // as the quoted element tclsh itself writes (`list a{b` → `a\{b`).
        // Emitting it raw made `proc extracted_proc {a{b} {…}` — an unbalanced
        // brace that breaks the whole generated command.
        assert!(
            eight.contains(r"proc extracted_proc {a\{b} {"),
            "8.x must capture only `a{{b`, quoted: {eight}"
        );
    }

    fn given(by_value: &[&str], by_name: &[&str]) -> Parameters {
        let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Parameters {
            by_value: owned(by_value),
            by_name: owned(by_name),
        }
    }

    #[test]
    fn render_call_braces_a_non_bare_captured_name() {
        // A bare-writable name keeps the bare form…
        assert_eq!(
            render_call("p", &given(&["plain"], &[])),
            "p $plain",
            "a bare name needs no braces"
        );
        // …and one that cannot be written bare gets the `${…}` spelling.
        // `$a{b}c` would parse as `$a` followed by the literal `{b}c` on both
        // 8.6.16 and 9.0.4, so passing it bare passes the wrong value.
        assert_eq!(
            render_call("p", &given(&["a{b}c"], &[])),
            "p ${a{b}c}",
            "a brace-bearing name must be passed braced"
        );
        // A by-name argument is a word, not a reference, so it is list-quoted
        // rather than braced.
        assert_eq!(
            render_call("p", &given(&[], &["a{b"])),
            r"p a\{b",
            "an unbalanced-brace name must reach the call as one word"
        );
        assert_eq!(
            render_call("p", &given(&[], &["plain"])),
            "p plain",
            "a bare by-name argument stays raw"
        );
    }

    #[test]
    fn extracted_call_passes_a_brace_bearing_name_braced() {
        // End-to-end, with the reference inside a braced body so the command
        // span is balanced and the segmenter hands over the complete word.
        let src = "if {1} {puts ${a{b}c}}\nputs done\n";
        let out = at_dialect(src, "if {1} {puts ${a{b}c}}", "tcl9.0")
            .expect("a selection")
            .apply(src);
        assert!(
            out.contains("extracted_proc ${a{b}c}"),
            "the generated call must brace the name: {out}"
        );
        assert!(
            !out.contains("extracted_proc $a{b}c"),
            "the bare form parses as `$a` plus literal text: {out}"
        );
    }

    #[test]
    fn tp_a_write_never_read_again_becomes_a_proc_local() {
        // `tmp` is not used after the selection, so it is a genuine local:
        // it becomes a proc local and stops leaking into the caller at all.
        let src = "set tmp 1\nputs done\n";
        let result = outcome(src, "set tmp 1").unwrap();
        assert!(
            result.contains("proc extracted_proc {} {\n    set tmp 1\n}"),
            "{result}"
        );
        assert!(!result.contains("upvar"), "no upvar needed: {result}");
    }

    // TP: caller-frame writes survive via upvar.
    /// The same command with its variable substitution switched off reads
    /// nothing: `-novariables` leaves `$name` as four literal characters, so
    /// asking the caller for `name` would invent a parameter. Which kinds a
    /// call runs is the registry's per-call answer, not a switch spelling
    /// matched in this module.
    ///
    /// Oracle (tclsh 9.0.4): original and extraction both print the literal
    /// `hello $name`.
    #[test]
    fn tp_a_substituting_call_can_switch_its_variable_reads_off() {
        let src = "set name world\nset msg [subst -novariables {hello $name}]\nputs $msg\n";
        let result = outcome(src, "set msg [subst -novariables {hello $name}]").unwrap();
        assert!(
            result.contains("proc extracted_proc {msgName} {"),
            "a disabled substitution reads nothing: {result}"
        );
        assert!(!result.contains("$name msg"), "{result}");
    }

    /// A `[…]` inside that argument runs even when variable substitution is
    /// off — the manpage's "nested inside a command still runs" — and its
    /// contents are ordinary script, so the read is the caller's after all.
    #[test]
    fn tp_a_substituted_bracket_reads_the_caller_even_with_variables_off() {
        let src = "set name world\nset msg [subst -novariables {hello [string toupper $name]}]\nputs $msg\n";
        let result = outcome(
            src,
            "set msg [subst -novariables {hello [string toupper $name]}]",
        )
        .unwrap();
        assert!(
            result.contains("proc extracted_proc {name msgName} {"),
            "the bracket still runs: {result}"
        );
    }

    /// That bracket is script in the caller's own frame, so a write it makes
    /// has to leave by name like any other. The script lexer sees one braced
    /// word here, so only the substitution grammar reaches inside it.
    ///
    /// Oracle (tclsh 9.0.4): original and extraction both print `1`; a proc
    /// local instead leaves the caller's `total` at `0`.
    #[test]
    fn tp_a_substituted_bracket_writes_through_to_the_caller() {
        let src = "set total 0\nset msg [subst {x[incr total]}]\nputs $total\n";
        let result = outcome(src, "set msg [subst {x[incr total]}]").unwrap();
        assert!(
            result.contains("upvar 1 $totalName total"),
            "the substituted bracket writes the caller's variable: {result}"
        );
        assert!(result.contains("extracted_proc total\n"), "{result}");
    }

    /// A command that performs Tcl substitution reads through its own braced
    /// argument, so that word is not the inert literal a braced word usually
    /// is: `subst {hello $name}` substitutes `$name`.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): the original prints
    /// `hello world`; so does the extraction.  Dropping the `name` parameter
    /// makes the rewritten call die with `can't read "name"`.
    #[test]
    fn tp_a_substituting_command_reads_through_its_braced_word() {
        let src = "set name world\nset msg [subst {hello $name}]\nputs $msg\n";
        let result = outcome(src, "set msg [subst {hello $name}]").unwrap();
        assert!(
            result.contains("proc extracted_proc {name msgName} {"),
            "the substituted name is the caller's: {result}"
        );
        assert!(result.contains("extracted_proc $name msg"), "{result}");
    }

    /// A braced word substitutes nothing, so the `$name` spelled inside one
    /// is not a variable the caller has to supply.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): the original prints the four
    /// characters `$notavar`; so does the extraction.  A `notavar` parameter
    /// makes the rewritten call die with `can't read "notavar"`.
    #[test]
    fn tp_a_braced_literal_is_not_a_variable_read() {
        let src = "set msg {$notavar}\nputs $msg\n";
        let result = outcome(src, "set msg {$notavar}").unwrap();
        assert!(
            result.contains("proc extracted_proc {msgName} {"),
            "a braced word reads nothing: {result}"
        );
        assert!(result.contains("extracted_proc msg\n"), "{result}");
    }

    /// The same rule reaches a lambda inside a callback word. `lsort`'s
    /// `-command` value is data to the script lexer, so the lambda's own
    /// parameters are neither the selection's reads nor the caller's to pass.
    ///
    /// Oracle: the original prints `1 2 3`; so does the extraction.
    #[test]
    fn tp_a_lambda_in_a_callback_word_is_not_a_parameter() {
        let src = "set items {3 1 2}\nset sorted [lsort -command {apply {{a b} {expr {$a - $b}}}} $items]\nputs $sorted\n";
        let result = outcome(
            src,
            "set sorted [lsort -command {apply {{a b} {expr {$a - $b}}}} $items]",
        )
        .unwrap();
        assert!(
            result.contains("proc extracted_proc {items sortedName} {"),
            "only the list is the caller's: {result}"
        );
        assert!(result.contains("extracted_proc $items sorted"), "{result}");
    }

    /// A name the selection reads *before* it writes is still an input. The
    /// list word of `foreach x $x` is evaluated before the loop binds `x`, so
    /// the caller has to hand that list over.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): the original prints `a` then
    /// `b`; so does the extraction.  A proc with no `x` parameter dies with
    /// `can't read "x": no such variable`.
    #[test]
    fn tp_a_read_before_a_loop_binding_stays_a_value_parameter() {
        let src = "set x {a b}\nforeach x $x {\n    puts $x\n}\nputs done\n";
        let result = outcome(src, "foreach x $x {\n    puts $x\n}").unwrap();
        assert!(
            result.contains("proc extracted_proc {x} {"),
            "the list the loop iterates comes from the caller: {result}"
        );
        assert!(result.contains("extracted_proc $x\n"), "{result}");
    }

    /// The same rule without a loop: a command evaluates its arguments before
    /// its own write lands, so `$y` reads what the caller set.
    ///
    /// Oracle: the original leaves `y` at 2; so does the extraction.
    #[test]
    fn tp_a_read_in_the_writing_command_stays_a_value_parameter() {
        let src = "set y 1\nset y [expr {$y + 1}]\nputs done\n";
        let result = outcome(src, "set y [expr {$y + 1}]").unwrap();
        assert!(
            result.contains("proc extracted_proc {y} {"),
            "the operand is the caller's value: {result}"
        );
        assert!(result.contains("extracted_proc $y\n"), "{result}");
    }

    /// A `[…]` inside a *braced* expression argument is script the script
    /// lexer cannot see: `expr` substitutes it, in the caller's own frame. The
    /// write it makes therefore has to leave by name like any other.
    ///
    /// Oracle: the original prints `1`; so does the extraction.  Without the
    /// `upvar` the caller's `x` stays `0`.
    #[test]
    fn tp_a_write_inside_a_braced_expression_is_carried_by_upvar() {
        let src = "set x 0\nif {[set x 1]} {\n    puts hi\n}\nputs $x\n";
        let result = outcome(src, "if {[set x 1]} {\n    puts hi\n}").unwrap();
        assert!(
            result.contains("upvar 1 $xName x"),
            "the expression's substitution writes the caller's variable: {result}"
        );
        assert!(result.contains("extracted_proc x\n"), "{result}");
    }

    /// A selection made *inside* a loop body still writes the caller's
    /// variable: a control-flow body shares the frame it sits in, so the
    /// "read after the selection?" question runs past the body's closing
    /// brace to the frame that owns the variable.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): original and extraction both
    /// print `6`.  Classifying `total` as a proc local prints `0`.
    #[test]
    fn tp_a_write_inside_a_loop_body_reaches_the_caller() {
        let src = "set total 0\nforeach n {1 2 3} {\n    incr total $n\n}\nputs $total\n";
        let result = outcome(src, "incr total $n").unwrap();
        assert!(
            result.contains("proc extracted_proc {n totalName} {\n    upvar 1 $totalName total\n"),
            "the loop body's write is the caller's write: {result}"
        );
        assert!(result.contains("extracted_proc $n total\n"), "{result}");
    }

    /// The enclosing body counts in full, not only the part after the
    /// selection: a loop runs again, so a read *above* the selection reads
    /// what the previous iteration assigned.
    ///
    /// Oracle: the original prints `0`, `1`, `3`; so does the extraction.
    #[test]
    fn tp_a_loop_carried_read_above_the_selection_keeps_the_upvar() {
        let src = "set total 0\nforeach n {1 2 3} {\n    puts $total\n    incr total $n\n}\n";
        let result = outcome(src, "incr total $n").unwrap();
        assert!(
            result.contains("upvar 1 $totalName total"),
            "the next iteration reads what this one wrote: {result}"
        );
        assert!(result.contains("extracted_proc $n total\n"), "{result}");
    }

    /// A `$name` inside a body that opens its own variable frame names *that*
    /// frame's variable, so it is neither a parameter of the extracted proc
    /// nor an argument at the call site — the caller has no such variable to
    /// pass.
    ///
    /// Oracle: the original defines `helper` and prints `done`; so does the
    /// extraction.  Asking the caller for `$name` dies with
    /// `can't read "name": no such variable`.
    #[test]
    fn tp_a_read_inside_a_nested_procs_body_is_not_a_parameter() {
        let src = "proc helper {name} {\n    puts \"hello $name\"\n}\nputs done\n";
        let result = outcome(src, "proc helper {name} {\n    puts \"hello $name\"\n}").unwrap();
        assert!(
            result.contains("proc extracted_proc {} {"),
            "the nested proc's parameter is nobody else's: {result}"
        );
        assert!(
            !result.contains("extracted_proc $name"),
            "the caller has no `name` to pass: {result}"
        );
    }

    /// A write nested in a control-flow body is still the caller's write.
    ///
    /// Classifying only the selection's *top-level* commands hides the `set
    /// total` inside the `foreach` body: `total` reads as never written and
    /// leaves as an ordinary value parameter whose assignment the caller
    /// never sees.  The loop variable is the mirror case — a `LoopVarList`
    /// binding is not a `VarWrite` — and would leave as a second value
    /// parameter, making the generated call read a `$n` the caller does not
    /// have.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): the original prints `6` and so
    /// does the extraction below, while `proc extracted_proc {n total}` /
    /// `extracted_proc $n $total` dies with `can't read "n": no such
    /// variable`.
    #[test]
    fn tp_a_write_nested_in_a_loop_body_is_carried_by_upvar() {
        let src = "set total 0\nforeach n {1 2 3} {\n    set total [expr {$total + $n}]\n}\nputs $total\n";
        let result = outcome(
            src,
            "foreach n {1 2 3} {\n    set total [expr {$total + $n}]\n}",
        )
        .unwrap();
        assert!(
            result.contains("proc extracted_proc {totalName} {\n    upvar 1 $totalName total\n"),
            "the nested write must reach the caller's frame: {result}"
        );
        assert!(
            result.contains("extracted_proc total\n"),
            "the call passes the variable's *name*: {result}"
        );
        assert!(
            !result.contains("extracted_proc $n"),
            "the loop variable is bound by the loop, not supplied by the caller: {result}"
        );
    }

    /// The same nesting through a `switch` clause body, which is not an
    /// `ArgRole::Body` argument at all: its arms are reached through the
    /// registry's own `CaseListSpec`, so the walk covers them only because it
    /// asks the shared same-frame walker rather than descending braces itself.
    #[test]
    fn tp_a_write_nested_in_a_switch_arm_is_carried_by_upvar() {
        let src = "set total 0\nswitch x {\n    x {\n        set total 5\n    }\n}\nputs $total\n";
        let result = outcome(src, "switch x {\n    x {\n        set total 5\n    }\n}").unwrap();
        assert!(
            result.contains("upvar 1 $totalName total"),
            "a switch arm's write must reach the caller's frame: {result}"
        );
        assert!(result.contains("extracted_proc total\n"), "{result}");
    }

    /// A `dict for` binds its key and value names on every iteration, so they
    /// are the loop's own locals rather than parameters the caller supplies —
    /// while the `lappend` target nested in the body still leaves by name.
    ///
    /// Oracle: the extraction below prints `a b` on tclsh 8.6.18 and 9.0.4,
    /// as the original does.
    #[test]
    fn tp_a_loops_pair_bindings_are_locals_not_parameters() {
        let src =
            "set d {a 1 b 2}\nset out {}\ndict for {k v} $d {\n    lappend out $k\n}\nputs $out\n";
        let result = outcome(src, "dict for {k v} $d {\n    lappend out $k\n}").unwrap();
        assert!(
            result.contains("proc extracted_proc {d outName} {\n    upvar 1 $outName out\n"),
            "only the dictionary is a value parameter: {result}"
        );
        assert!(result.contains("extracted_proc $d out"), "{result}");
    }

    /// The nesting stops at a fresh variable frame.  A `proc` body inside the
    /// selection writes *that* proc's local, so classifying it as the
    /// selection's write would emit an `upvar` for a variable the moved code
    /// never touches.
    #[test]
    fn tp_a_nested_procs_own_writes_are_not_the_selections() {
        let src = "set inner 0\nproc helper {} {\n    set inner 1\n}\nputs $inner\n";
        let result = outcome(src, "proc helper {} {\n    set inner 1\n}").unwrap();
        assert!(
            result.contains("proc extracted_proc {} {"),
            "the nested proc's local is nobody's parameter: {result}"
        );
        assert!(
            !result.contains("upvar"),
            "no caller-frame write happened here: {result}"
        );
    }

    /// The mirror question — "is this variable read *after* the selection?" —
    /// is asked over the tail's statement tree too.  `incr total` carries no
    /// `$total` for the text scan to find, so a top-level-only tail scan
    /// would classify the write as a proc local and lose the caller's
    /// value.
    #[test]
    fn tp_a_role_named_read_nested_after_the_selection_keeps_the_upvar() {
        let src = "set total 0\nset total 5\nif {1} {\n    incr total\n}\n";
        let result = outcome(src, "set total 5").unwrap();
        assert!(
            result.contains("upvar 1 $totalName total"),
            "the later nested read makes `total` a live-out: {result}"
        );
        assert!(result.contains("extracted_proc total\n"), "{result}");
    }

    /// Oracle, tclsh 8.6 to 9.1: every program prints the value of the round
    /// before; as a value parameter or a local it is the first one or missing.
    #[test]
    fn tp_a_value_for_the_next_round_of_a_loop_is_carried_by_upvar() {
        for (open, close) in [
            ("foreach i {a b c} {", "}"),
            ("dict for {i j} {a 1 b 2} {", "}"),
            ("lmap i {a b c} {", "}"),
            ("for {set i 0} {$i < 3} {incr i} {", "}"),
            ("foreach j {1 2} {foreach i {a b} {", "}}"),
            ("foreach i {a b c} {if {$i ne {}} {", "}}"),
            ("set i x\ntime {", "} 2"),
        ] {
            for (selection, prev) in [
                ("puts $prev$i\nset prev $i", "set prev none\n"),
                ("if {[info exists prev]} {puts $prev}\nset prev $i", ""),
            ] {
                let script = format!("{prev}{open}\n{selection}\n{close}\n");
                for source in [script.clone(), format!("proc f {{}} {{\n{script}}}\nf\n")] {
                    let result = outcome(&source, selection).unwrap();
                    assert!(result.contains("upvar 1 $prevName prev"), "{result}");
                }
            }
        }
    }

    /// Oracle, tclsh 8.6 to 9.1: `$x eq {$q}` compares with the text `$q`.
    #[test]
    fn tn_a_braced_operand_reads_no_variable() {
        for (selection, params) in [
            ("if {$x eq {$q}} {puts 1}", "{x}"),
            (
                "if {[string length $x] == 2 && {a$q} ne $y} {puts 1}",
                "{x y}",
            ),
            ("if {$x eq \"$q\"} {puts 1}", "{q x}"),
            ("puts [expr {$x in {a $q}}]", "{x}"),
        ] {
            let source = format!("set x {{$q}}\nset y 1\n{selection}\n");
            let result = outcome(&source, selection).unwrap();
            assert!(
                result.contains(&format!("proc extracted_proc {params} {{")),
                "{result}"
            );
        }
    }

    #[test]
    fn tn_a_value_of_one_round_stays_local() {
        let source = "foreach i {a b} {\nset t $i\nputs $t\n}\n";
        let result = outcome(source, "set t $i\nputs $t").unwrap();
        assert!(result.contains("proc extracted_proc {i} {"), "{result}");
        // A new call of `f` has a new frame.
        let source = "foreach i {a b} {\nproc f {x} {\nputs $x\nset x 1\n}\nf $i\n}\n";
        let result = outcome(source, "puts $x\nset x 1").unwrap();
        assert!(result.contains("proc extracted_proc {x} {"), "{result}");
    }

    #[test]
    fn tp_a_write_read_after_the_selection_is_carried_by_upvar() {
        // With a value parameter the original
        // printed `after=1` and the refactored one printed `after=0`.
        let src = "set x 0\nset x 1\nputs $x\nputs \"after=$x\"\n";
        let result = outcome(src, "set x 1\nputs $x").unwrap();
        assert!(
            result.contains("upvar 1 $xName x"),
            "the write must reach the caller's frame: {result}"
        );
        assert!(
            result.contains("extracted_proc x\n"),
            "the call passes the variable's *name*: {result}"
        );
        assert!(result.contains("puts \"after=$x\""), "{result}");
    }

    #[test]
    fn tp_the_definition_lands_after_the_file_prologue() {
        // Not at line 0: a definition inserted above `package require` would
        // sit before the dialect/package setup it may depend on.
        let src = "package require Tcl\nset x 5\nputs $x\n";
        let result = outcome(src, "puts $x").unwrap();
        let package_line = result.find("package require Tcl").unwrap();
        let proc_line = result.find("proc extracted_proc").unwrap();
        assert!(package_line < proc_line, "{result}");
    }

    #[test]
    fn tp_the_generated_name_avoids_a_collision() {
        let src = "proc extracted_proc {} {}\nset x 5\nputs $x\n";
        let result = outcome(src, "puts $x").unwrap();
        assert!(result.contains("proc extracted_proc_2 {x}"), "{result}");
    }

    // FP/TN: refusals that keep behaviour.

    #[test]
    fn fp_refuses_a_selection_containing_return() {
        let src = "proc f {} {\n    set x 1\n    return $x\n}\n";
        let reason = outcome(src, "return $x").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_containing_break() {
        let src = "foreach i {1 2 3} {\n    break\n}\n";
        let reason = outcome(src, "break").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_containing_continue() {
        let src = "foreach i {1 2 3} {\n    continue\n}\n";
        let reason = outcome(src, "continue").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    /// `$s` in the braced words is text of a message format.
    #[test]
    fn tp_text_that_may_be_data_is_no_value_argument() {
        let line = "say k1 {x \"%1$s\"}";
        let source = format!("{line}\nsay k2 {{y \"%1$s\"}}\n");
        assert!(
            outcome(&source, line)
                .unwrap()
                .contains("\nextracted_proc s\n")
        );
    }

    #[test]
    fn tp_a_link_to_a_variable_of_another_namespace_goes_by_name() {
        let line = "set now $delta; set delta 2";
        let source = format!("proc p {{}} {{\n    variable t::delta\n    {line}\n}}\n");
        let after = outcome(&source, line).unwrap();
        assert!(after.contains("\n    extracted_proc delta\n"), "{after}");
    }

    #[test]
    fn fp_refuses_a_rooted_frame_command() {
        for link in ["::global n", "::variable n", "puts [::uplevel 1 {set n}]"] {
            let source = format!("proc p {{}} {{\n    {link}\n    set n 1\n}}\n");
            assert!(outcome(&source, link).is_err(), "{link}");
        }
    }

    #[test]
    fn fp_refuses_a_selection_containing_global() {
        let src = "proc f {} {\n    global config\n    puts $config\n}\n";
        let reason = outcome(src, "global config").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_containing_upvar() {
        let src = "proc f {n} {\n    upvar 1 $n local\n}\n";
        let reason = outcome(src, "upvar 1 $n local").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    /// Oracle (tclsh 8.6, 9.0): `f {a 1}` prints 1, and fails with `can't read
    /// "a"` once the selection runs in a proc of its own.
    #[test]
    fn fp_refuses_variables_named_by_the_keys_of_a_dictionary() {
        let src = "proc f {q} {\n    dict with q {}\n    puts $a\n}\nf {a 1}\n";
        let reason = outcome(src, "dict with q {}").unwrap_err();
        assert!(reason.contains("computed"), "{reason}");
    }

    /// Oracle (tclsh 8.6, 9.0): both programs print 1; with `t` left in the
    /// new proc, they fail with `can't read "t"`.
    #[test]
    fn tp_a_variable_that_is_used_without_being_named_is_passed_by_name() {
        for rest in [
            "puts [set $n]",
            "puts [uplevel 0 {set t}]",
            "h",
            "dict with d {}",
        ] {
            let program = |line: &str| {
                format!(
                    "proc f {{n d}} {{\n    {line}\n    {rest}\n}}\n\
                     proc h {{}} {{uplevel 1 {{puts $t}}}}\nf t {{}}\n"
                )
            };
            let expected = format!(
                "proc extracted_proc {{tName}} {{\n    upvar 1 $tName t\n    \
                 set t 1\n}}\n\n{}",
                program("extracted_proc t")
            );
            assert_extracts(&program("set t 1"), "set t 1", &expected);
        }
    }

    /// Oracle (tclsh 8.6, 9.0): both programs print 2; with `$t` as a value
    /// the second prints 1.
    #[test]
    fn tp_a_write_through_a_link_to_a_computed_name_keeps_the_others_by_name() {
        let program = |lines: &str| {
            format!("proc f {{n}} {{\n    upvar 0 $n b\n    set t 1\n    {lines}\n}}\nf t\n")
        };
        let selection = "set b 2\n    puts $t";
        let expected = format!(
            "proc extracted_proc {{bName tName}} {{\n    upvar 1 $bName b\n    \
             upvar 1 $tName t\n    {selection}\n}}\n\n{}",
            program("extracted_proc b t")
        );
        assert_extracts(&program(selection), selection, &expected);
    }

    /// Oracle (tclsh 8.4–9.1): both programs print 2; the formal `{sp aceName}`
    /// is a parameter `sp` with a default.
    #[test]
    fn tp_a_name_with_a_space_is_one_parameter() {
        let selection = "set \"sp ace\" 2";
        assert_extracts(
            &format!("{selection}\nputs ${{sp ace}}\n"),
            selection,
            "proc extracted_proc {{{sp aceName}}} {\n    upvar 1 ${sp aceName} {sp ace}\n    \
             set \"sp ace\" 2\n}\n\nextracted_proc {sp ace}\nputs ${sp ace}\n",
        );
    }

    /// Oracle (tclsh 8.4–9.1): each program fails with `can't read "x"`
    /// when the new procedure or its caller doesn't get the variable.
    #[test]
    fn tp_an_escaped_reference_in_an_expression_is_a_read() {
        for (line, moves) in [
            ("puts [expr \\$x*2]", true),
            ("puts [expr \"\\$x*2\"]", true),
            ("puts [subst \\$x]", false),
        ] {
            let src = format!("set x 4\n{line}\n");
            if moves {
                let result = outcome(&src, line).unwrap();
                assert!(result.contains("extracted_proc $x\n"), "{result}");
            }
            let result = outcome(&src, "set x 4").unwrap();
            assert!(result.contains("extracted_proc x\n"), "{result}");
        }
    }

    /// Oracle (tclsh 8.6, 9.0): each program prints 8, and 3 with `$t` as a
    /// value.
    #[test]
    fn tp_a_read_of_a_variable_that_is_written_under_another_name_goes_by_name() {
        let selection = "set q 8\nputs $t";
        for link in ["upvar 0 t q", "upvar #0 t q"] {
            let program = |lines: &str| format!("set t 3\n{link}\n{lines}\n");
            let expected = format!(
                "set t 3\n{link}\nproc extracted_proc {{qName tName}} {{\n    \
                 upvar 1 $qName q\n    upvar 1 $tName t\n    set q 8\n    puts $t\n}}\n\n\
                 extracted_proc q t\n"
            );
            assert_extracts(&program(selection), selection, &expected);
        }
        let inside = |lines: &str| {
            format!("proc f {{}} {{\n    set t 3\n    upvar 0 t q\n    {lines}\n}}\nf\n")
        };
        let lines = "set q 8\n    puts $t";
        assert!(
            outcome(&inside(lines), lines)
                .unwrap()
                .contains("extracted_proc q t\n")
        );
        // One link alone changes nothing.
        let one = "proc f {n t} {\n    upvar 1 $n q\n    set q 8\n    puts $t\n}\n";
        let result = outcome(one, lines).unwrap();
        assert!(result.contains("extracted_proc $t q\n"), "{result}");
    }

    /// Oracle (tclsh 8.6, 9.0): each program prints 2, and fails with
    /// `can't read "t"` without the name.
    #[test]
    fn tp_a_call_that_sets_a_variable_through_uplevel_gets_its_name() {
        for (call, read) in [
            ("h", "$t"),
            ("do {set t 2}", "$t"),
            ("do {set t 2}", "[set t]"),
        ] {
            let program = |line: &str| {
                format!(
                    "proc f {{}} {{\n    {line}\n    puts {read}\n}}\n\
                     proc h {{}} {{uplevel 1 {{set t 2}}}}\n\
                     proc do {{body}} {{uplevel 1 $body}}\nf\n"
                )
            };
            let expected = format!(
                "proc extracted_proc {{tName}} {{\n    upvar 1 $tName t\n    \
                 {call}\n}}\n\n{}",
                program("extracted_proc t")
            );
            assert_extracts(&program(call), call, &expected);
        }
    }

    /// Oracle (tclsh 8.5–9.1): each program prints 7, and 1 once the selection
    /// runs in a proc of its own.
    #[test]
    fn fp_refuses_a_case_list_that_is_put_together_at_run_time() {
        for selection in [
            "switch $k [list x {set t 7} default {}]",
            "switch $k [list x $s default {}]",
            "switch $k \"x {set t 7}\"",
            "switch -- $k $c",
        ] {
            let src = format!(
                "proc f {{k s c}} {{\n    set t 1\n    {selection}\n    puts $t\n}}\n\
                 f x {{set t 7}} {{x {{set t 7}}}}\n"
            );
            let reason = outcome(&src, selection).unwrap_err();
            assert!(reason.contains("put together"), "{selection}: {reason}");
        }
    }

    #[test]
    fn fp_refuses_a_computed_variable_write() {
        let src = "set n counter\nset $n 1\nputs $counter\n";
        let reason = outcome(src, "set $n 1").unwrap_err();
        assert!(reason.contains("computed"), "{reason}");
    }

    #[test]
    fn fp_refuses_an_array_element_write() {
        let src = "set a(x) 1\nputs $a(x)\n";
        let reason = outcome(src, "set a(x) 1").unwrap_err();
        assert!(reason.contains("array element"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_inside_a_namespace_eval() {
        let src = "namespace eval app {\n    set x 1\n    puts $x\n}\n";
        let reason = outcome(src, "puts $x").unwrap_err();
        assert!(reason.contains("namespace"), "{reason}");
    }

    #[test]
    fn tn_no_action_for_an_empty_selection() {
        let registry = super::super::test_registry();
        let mut analyser = Analyser::new();
        let src = "set x 1\n";
        let analysis = analyser.analyse(src, "tcl9.0").clone();
        assert!(extract_proc(src, (0, 0), &analysis, &registry).is_none());
    }

    #[test]
    fn tn_no_action_for_a_selection_covering_no_whole_command() {
        // Half a word is not a command: nothing is offered rather than
        // something wrong being offered.
        let src = "set x 1\n";
        assert!(at(src, "et x").is_none());
    }

    #[test]
    fn tn_no_action_for_a_whitespace_only_selection() {
        let src = "set x 1\n\n\nputs $x\n";
        assert!(at(src, "\n\n\n").is_none());
    }

    // Dialect drift.

    /// iRules' `}{` ghost word separator (no space between an `if`'s
    /// condition and its body — the idiom every real iRule uses) must be
    /// read under the document's own grammar, never the segmenter's
    /// default.  Under the default grammar `{$x}{ … }` reads as one
    /// *composite* word (`{cond}` welded to `{body}`), so `if` sees a single
    /// argument instead of the required condition + body pair and
    /// `enclosing_scope`'s `ArgRole::Body` descent cannot find a body to
    /// descend into at all; under `f5-irules` it splits at the `}{`
    /// boundary into the ordinary two-word `if {cond} {body}` shape.  If
    /// `extract_proc` ever again resolved its scope through a dialect-blind
    /// segmenter call, this selection would find no enclosing `if` body and
    /// the extraction would run against the whole `proc`'s scope instead —
    /// wrong, though not `None` (the top-level `proc` body still exists),
    /// so the two grammars must be told apart to catch the drift.
    #[test]
    fn extracts_an_irule_selection_across_the_brace_separator_idiom() {
        let snippet = "if {$x}{ set y 1 }";
        // Document the drift this test guards: the same text really does
        // segment differently under the two grammars.
        let default_cmds = tcl_compiler::segmenter::segment_commands(snippet);
        assert_eq!(
            default_cmds[0].argv.len(),
            2, // `if` + one composite `{$x}{ set y 1 }` argument
            "default grammar must weld `}}{{` into one word: {:?}",
            default_cmds[0].texts
        );
        let irules_cmds = tcl_compiler::segmenter::segment_commands_with_offset_and_config(
            snippet,
            0,
            tcl_lexer::LexerConfig::for_dialect("f5-irules"),
        );
        assert_eq!(
            irules_cmds[0].argv.len(),
            3, // `if` + condition + body, split at `}{`
            "iRules grammar must split `}}{{` into two words: {:?}",
            irules_cmds[0].texts
        );

        // The end-to-end refactor: a selection inside the if-body only
        // resolves to that body's scope when `extract_proc` threads the
        // document's own (iRules) grammar into its own segmentation.
        let src = "proc handler {} {\n    if {$x}{\n        set y 1\n        set y 2\n    }\n    puts done\n}\n";
        let result = at_dialect(src, "set y 1\n        set y 2", "f5-irules").expect("a selection");
        assert!(
            result.disabled.is_none(),
            "must not decline: {:?}",
            result.disabled
        );
        let applied = result.apply(src);
        assert!(
            applied.contains("proc extracted_proc {} {\n    set y 1\n    set y 2\n}"),
            "the extracted proc must be exactly the if-body's two commands: {applied}"
        );
        assert!(
            applied.contains("if {$x}{\n        extracted_proc\n    }"),
            "the call must replace only the if-body's contents, in place: {applied}"
        );
    }

    // Unit-level helpers.

    #[test]
    fn variable_references_collects_bare_and_braced_names() {
        let found = variable_references(
            "puts $a ${b} $c_1",
            tcl_lexer::LexerConfig::for_dialect("tcl9.0"),
        );
        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            vec!["a".to_string(), "b".to_string(), "c_1".to_string()]
        );
    }
}
