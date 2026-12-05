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

//! Byte-array corruption detection (S110).
//!
//! A **correctness** shimmer, distinct from the S100/S101/S102 *performance*
//! family. Tcl byte arrays (binary data) and character strings are different
//! internal representations. When a byte array is forced through a
//! character-string operation and then written back to a byte sink, every byte
//! `>= 0x80` is silently re-encoded (latin-1 decode → UTF-8 encode, or pushed
//! out of the `0..255` range by case folding), corrupting the data. In iRules
//! this is the canonical `*::payload replace` rewrite bug
//! ([F5 K22406348](https://my.f5.com/manage/s/article/K22406348)); in plain
//! Tcl it is `binary format` → `string …` → byte sink.
//!
//! The check is a small forward dataflow over the SSA graph tracking *byte
//! provenance* per value:
//!
//! - [`ByteProv::Binary`] — the value currently has a byte-array intrep (safe
//!   to write to a byte sink). Sources: `*::payload` getters
//!   ([`CommandSpec::byte_array_payload`]) and any command / subcommand whose
//!   declared return type is `TclType::ByteArray`.
//! - [`ByteProv::Damaged`] — a binary-sourced value that has since been coerced
//!   to a character string (interpolation, a [`ByteArrayEffect::Coerces`] /
//!   [`ByteArrayEffect::CaseFolds`] transform, `expr`, …). Writing it to a
//!   byte sink corrupts it.
//!
//! A [`ByteArrayEffect::Rebinarifies`] statement (`binary scan $v …`)
//! re-installs the byte-array rep on its value operand in place — the
//! documented fix — and clears [`ByteProv::Damaged`].
//!
//! Every command-specific fact — which forms are sources, sinks, transforms,
//! encoders, or re-binarifiers, and the labels used in messages — is registry
//! data ([`ByteArrayEffect`], return types, [`BytePayloadSpec`]); this pass
//! never matches a command or subcommand by name.
//!
//! See `docs/design/compiler/byte-array-corruption.md`.
//!
//! [`CommandSpec::byte_array_payload`]: tcl_registry::CommandSpec::byte_array_payload

use std::collections::HashMap;
use tcl_core_types::DiagCode;

use tcl_lexer::Span;
use tcl_registry::{ByteArrayEffect, BytePayloadSpec, TclType};

use tcl_analysis::sccp::cfg_order;
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction};
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::registry_invocation::NormalRepresentationInvocation;
use tcl_lowering::ssa::{SsaFunction, Symbol, ValueKey};
use tcl_source::words::WordExpr;
use tcl_source::words::WordPart;

use std::collections::HashSet;

use super::ShimmerWarning;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;

/// Byte-array provenance of a tracked value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteProv {
    /// Currently a byte array — safe at a byte sink.
    Binary,
    /// Binary-sourced but coerced to a character string.
    Damaged,
}

/// Provenance of a value plus the spans/labels for the diagnostic.
#[derive(Debug, Clone)]
struct ByteProvInfo {
    state: ByteProv,
    /// Where the binary data originated (`None` when sourced inline at a use).
    source_range: Option<Span>,
    source_label: String,
    /// Where the value was coerced to a character string (`None` until coerced).
    coercion_range: Option<Span>,
    coercion_label: String,
}

impl ByteProvInfo {
    /// A freshly-sourced byte array (no coercion yet).
    fn binary(source_range: Option<Span>, source_label: String) -> Self {
        Self {
            state: ByteProv::Binary,
            source_range,
            source_label,
            coercion_range: None,
            coercion_label: String::new(),
        }
    }

    /// A damaged value derived from `origin`, coerced at `coercion`.
    fn damaged(origin: &Self, coercion_range: Option<Span>, coercion_label: String) -> Self {
        Self {
            state: ByteProv::Damaged,
            source_range: origin.source_range,
            source_label: origin.source_label.clone(),
            coercion_range,
            coercion_label,
        }
    }
}

/// Registry-declared S110 classification of one `[cmd arg…]` form, resolved
/// through the command spec (and its subcommand when the first arg names one).
/// No command or subcommand names are matched here: the effect, the
/// byte-array-source flag, the operand window, and the diagnostic label are
/// all spec data.
struct CmdEffect {
    /// Effect declared on the resolved subcommand or on the bare command.
    effect: ByteArrayEffect,
    /// Whether the form's declared return type is `TclType::ByteArray` — a
    /// binary source (`binary format` / `binary decode` / `encoding
    /// convertto`).
    returns_byte_array: bool,
    /// Index of the first value-operand argument: `1` when the classification
    /// came from a subcommand word, `0` for a bare command.
    operand_start: usize,
    /// Spec-derived diagnostic label — `cmd` or `cmd subcommand` (the
    /// subcommand's canonical spec name, so abbreviations normalise).
    label: String,
}

impl CmdEffect {
    fn selected(invocation: &NormalRepresentationInvocation) -> Self {
        Self {
            effect: invocation.byte_array_effect(),
            returns_byte_array: invocation.returns_byte_array(),
            operand_start: invocation.argument_offset(),
            label: invocation.diagnostic_label(),
        }
    }
}

fn with_payload_arguments<T>(
    invocation: &NormalRepresentationInvocation,
    select: impl FnOnce(tcl_registry::InvocationArguments<'_>) -> T,
) -> T {
    let values: Vec<_> = (0..invocation.argument_count())
        .map(|index| invocation.argument_literal(index))
        .collect();
    let words: Vec<_> = values
        .iter()
        .enumerate()
        .map(
            |(index, value)| match invocation.effective_words().words.get(index + 1) {
                Some(WordExpr::Expand { .. }) => tcl_registry::InvocationWord::Expanded,
                Some(WordExpr::Opaque { .. }) => tcl_registry::InvocationWord::Opaque,
                _ => value.as_deref().map_or(
                    tcl_registry::InvocationWord::Dynamic,
                    tcl_registry::InvocationWord::Literal,
                ),
            },
        )
        .collect();
    select(tcl_registry::InvocationArguments::structured(&words))
}

fn payload_is_getter(invocation: &NormalRepresentationInvocation) -> bool {
    with_payload_arguments(invocation, BytePayloadSpec::is_getter_invocation) == Some(true)
}

fn payload_data_index(
    layout: BytePayloadSpec,
    invocation: &NormalRepresentationInvocation,
) -> Option<usize> {
    with_payload_arguments(invocation, |arguments| {
        layout.replace_data_arg_for_invocation(arguments)
    })
}

/// Join byte provenance over several inputs — DAMAGED dominates BINARY
/// (may-corrupt); the first non-empty source of each state is kept for the
/// diagnostic.
fn join_prov(infos: impl IntoIterator<Item = Option<ByteProvInfo>>) -> Option<ByteProvInfo> {
    let mut damaged: Option<ByteProvInfo> = None;
    let mut binary: Option<ByteProvInfo> = None;
    for info in infos.into_iter().flatten() {
        match info.state {
            ByteProv::Damaged if damaged.is_none() => damaged = Some(info),
            ByteProv::Binary if binary.is_none() => binary = Some(info),
            _ => {}
        }
    }
    damaged.or(binary)
}

/// Build the S110 warning, with related spans pointing at the binary source
/// and the coercion site.
fn byte_warning(
    span: Span,
    variable: &str,
    info: &ByteProvInfo,
    message: String,
) -> ShimmerWarning {
    let mut related: Vec<(Span, String)> = Vec::new();
    if let Some(src) = info.source_range {
        related.push((src, format!("binary data from {} here", info.source_label)));
    }
    if let Some(coerce) = info.coercion_range
        && Some(coerce) != info.source_range
    {
        let label = if info.coercion_label.is_empty() {
            "string operation"
        } else {
            &info.coercion_label
        };
        related.push((
            coerce,
            format!("treated as a character string by {label} here"),
        ));
    }
    let command = if info.coercion_label.is_empty() {
        info.source_label.clone()
    } else {
        info.coercion_label.clone()
    };
    ShimmerWarning {
        span,
        variable: variable.to_owned(),
        from_type: TclType::ByteArray,
        to_type: TclType::String,
        command,
        in_loop: false,
        code: DiagCode::S110,
        message,
        related,
    }
}

/// Forward byte-provenance dataflow state for one function.
struct ByteCorruption<'a> {
    context: super::ShimmerContext<'a>,
    folded: &'a HashMap<ValueKey, tcl_analysis::value_transfer::FoldedType>,
    prov: HashMap<ValueKey, ByteProvInfo>,
    warnings: Vec<ShimmerWarning>,
}

impl<'a> ByteCorruption<'a> {
    fn new(
        context: super::ShimmerContext<'a>,
        folded: &'a HashMap<ValueKey, tcl_analysis::value_transfer::FoldedType>,
        _payload_layouts: &HashMap<&'static str, BytePayloadSpec, impl std::hash::BuildHasher>,
    ) -> Self {
        Self {
            context,
            folded,
            prov: HashMap::new(),
            warnings: Vec::new(),
        }
    }

    /// Representation evidence as a byte source: each definition of the
    /// statement the registry classification left untracked, whose
    /// producing evaluation constructed a byte array, holds binary data
    /// from here — the fact the route states, not a lattice string.
    fn track_constructed_bytes(&mut self, defs: &HashMap<Symbol, u32>, span: Span, label: &str) {
        for (&sym, &ver) in defs {
            let key = (sym, ver);
            if self.prov.contains_key(&key) {
                continue;
            }
            let constructed = self
                .folded
                .get(&key)
                .and_then(tcl_analysis::value_transfer::FoldedType::constructed_intrep);
            if constructed == Some(TclType::ByteArray) {
                self.prov
                    .insert(key, ByteProvInfo::binary(Some(span), label.to_owned()));
            }
        }
    }

    /// Run the dataflow over the function's executable blocks in CFG order,
    /// joining phis first, and return the accumulated warnings.
    fn run(
        mut self,
        cfg: &CfgFunction,
        ssa: &SsaFunction,
        executable_blocks: &HashSet<BlockId>,
    ) -> Vec<ShimmerWarning> {
        for block_id in cfg_order(cfg) {
            if !executable_blocks.contains(&block_id) {
                continue;
            }
            let Some(ssa_block) = ssa.blocks.get(&block_id) else {
                continue;
            };

            for phi in &ssa_block.phis {
                let joined = join_prov(
                    phi.incoming
                        .values()
                        .filter(|&&v| v > 0)
                        .map(|&v| self.prov.get(&(phi.name, v)).cloned()),
                );
                if let Some(joined) = joined {
                    self.prov.insert((phi.name, phi.version), joined);
                }
            }

            for (index, ss) in ssa_block.statements.iter().enumerate() {
                if let Some(versions) = ssa
                    .value_clobbers
                    .get(&block_id)
                    .and_then(|markers| markers.get(&index))
                {
                    for (&symbol, &(prior, fresh)) in versions {
                        if let Some(provenance) = self.prov.get(&(symbol, prior)).cloned() {
                            self.prov.insert((symbol, fresh), provenance);
                        }
                    }
                }
                let source = tcl_lowering::ssa::SsaSourceView::at_statement(ssa, block_id, index);
                match &ss.statement {
                    Statement::AssignValue { name, span, .. } => {
                        self.track_assign_value(name, *span, &ss.defs, source);
                        self.track_constructed_bytes(&ss.defs, *span, "a computed byte array");
                    }
                    Statement::AssignExpr { name, span, .. } => {
                        self.track_assign_expr(name, *span, &ss.defs, source);
                    }
                    Statement::Call { span, .. } => {
                        self.track_call(*span, &ss.defs, &ss.uses, source);
                        self.track_constructed_bytes(&ss.defs, *span, "a computed byte array");
                    }
                    _ => {}
                }
            }
        }
        self.warnings
    }

    fn selected_invocation(
        &self,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
    ) -> Option<NormalRepresentationInvocation> {
        self.context.invocation(ssa.source_tokens()?)
    }

    fn nested_invocation(
        &self,
        word: &WordExpr,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
    ) -> Option<NormalRepresentationInvocation> {
        let parent = ssa.source_tokens()?;
        let config = self.context.config();
        let mut tokens = tcl_binding::word_subst::whole_word_command_tokens(word, config)?;
        tokens.inherit_nested_bindings(parent);
        self.context.invocation(&tokens)
    }

    fn operand_prov(
        &self,
        invocation: &NormalRepresentationInvocation,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
        depth: u32,
    ) -> Option<ByteProvInfo> {
        if invocation.byte_array_effect() == ByteArrayEffect::Encodes {
            return self.arg_byte_prov(&invocation.encoded_value_word()?, ssa, depth);
        }
        let start = invocation.argument_offset().saturating_add(1);
        join_prov(
            invocation
                .effective_words()
                .words
                .get(start..)?
                .iter()
                .map(|word| self.arg_byte_prov(word, ssa, depth)),
        )
    }

    /// Object provenance follows the exact executed read, including reads
    /// before and after an embedded alias or contents mutation.
    fn arg_byte_prov(
        &self,
        word: &WordExpr,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
        depth: u32,
    ) -> Option<ByteProvInfo> {
        if tcl_source::limits::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return None;
        }
        if word.sole_variable_substitution().is_some() {
            return self.read_byte_provenance(word, ssa);
        }
        if let Some(invocation) = self.nested_invocation(word, ssa) {
            let ce = CmdEffect::selected(&invocation);
            if invocation.byte_array_payload().is_some() && payload_is_getter(&invocation) {
                return Some(ByteProvInfo::binary(None, ce.label));
            }
            if ce.effect != ByteArrayEffect::Encodes && ce.returns_byte_array {
                return Some(ByteProvInfo::binary(None, ce.label));
            }
            let operand = self.operand_prov(&invocation, ssa, depth + 1);
            return match ce.effect {
                ByteArrayEffect::Encodes => Some(match operand {
                    Some(op) => ByteProvInfo::damaged(&op, None, ce.label),
                    None => ByteProvInfo::binary(None, ce.label),
                }),
                ByteArrayEffect::Transparent => operand,
                ByteArrayEffect::CaseFolds
                | ByteArrayEffect::Coerces
                | ByteArrayEffect::None
                | ByteArrayEffect::Rebinarifies { .. } => {
                    operand.map(|inner| ByteProvInfo::damaged(&inner, None, ce.label))
                }
            };
        }
        let WordExpr::Template { parts, .. } = word else {
            return None;
        };
        let joined = join_prov(parts.iter().map(|part| {
            let expression = match part {
                WordPart::Variable { spelling, source } => WordExpr::Variable {
                    spelling: spelling.clone(),
                    source: source.clone(),
                },
                WordPart::CommandSubstitution { spelling, source } => {
                    WordExpr::CommandSubstitution {
                        spelling: spelling.clone(),
                        source: source.clone(),
                    }
                }
                WordPart::Text { .. } | WordPart::Opaque { .. } => return None,
            };
            self.arg_byte_prov(&expression, ssa, depth + 1)
        }));
        joined.map(|info| ByteProvInfo::damaged(&info, None, "interpolation".to_owned()))
    }

    /// A positioned read may have several represented reaching writes even
    /// when no single SSA version describes its contents. The shared contents
    /// owner proves their physical cells; display names never select producers.
    fn read_byte_provenance(
        &self,
        word: &WordExpr,
        source: tcl_lowering::ssa::SsaSourceView<'_>,
    ) -> Option<ByteProvInfo> {
        let read = source.read_word(word)?;
        if let Some(version) = read.version {
            return self.prov.get(&(read.symbol, version)).cloned();
        }
        let contents = source.read_word_contents(word, self.context.registry())?;
        if contents.unknown_residual || contents.includes_incoming {
            return None;
        }
        join_prov(contents.writes.iter().map(|&(block, index)| {
            let statement = source
                .function()
                .blocks
                .get(&block)?
                .statements
                .get(index)?;
            let version = *statement.defs.get(&read.symbol)?;
            self.prov.get(&(read.symbol, version)).cloned()
        }))
    }

    fn track_assign_value(
        &mut self,
        name: &str,
        span: Span,
        defs: &HashMap<Symbol, u32>,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
    ) {
        let Some(assignment) = self
            .selected_invocation(ssa)
            .and_then(|invocation| invocation.value_assignment())
        else {
            return;
        };
        self.track_stored_value(name, &assignment.value, span, defs, ssa);
    }

    fn track_stored_value(
        &mut self,
        name: &str,
        word: &WordExpr,
        span: Span,
        defs: &HashMap<Symbol, u32>,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
    ) {
        let nm = tcl_syntax::naming::split_element_ref(name).map_or(name, |(root, _)| root);
        let Some(sym) = ssa.symbol(nm) else {
            return;
        };
        let Some(&version) = defs.get(&sym) else {
            return;
        };
        let key = (sym, version);
        if let Some(nested) = self.nested_invocation(word, ssa) {
            let ce = CmdEffect::selected(&nested);
            let operand = self.operand_prov(&nested, ssa, 1);
            if ce.effect == ByteArrayEffect::Encodes {
                if let Some(op) = operand {
                    let message = format!(
                        "Byte-array corruption: '{}' on binary data from {} double-encodes it — \
                         the bytes are reinterpreted as characters and re-encoded. Decode with \
                         'encoding convertfrom' or keep it a byte array (S110)",
                        ce.label, op.source_label
                    );
                    self.warnings.push(byte_warning(span, nm, &op, message));
                }
                self.prov
                    .insert(key, ByteProvInfo::binary(Some(span), ce.label));
                return;
            }
            if nested.byte_array_payload().is_some() && payload_is_getter(&nested)
                || ce.returns_byte_array
            {
                self.prov
                    .insert(key, ByteProvInfo::binary(Some(span), ce.label));
                return;
            }
            self.apply_byte_array_effect(&ce, key, span, nm, operand);
            return;
        }
        if let Some(mut info) = self.arg_byte_prov(word, ssa, 0) {
            if info.coercion_label == "interpolation" {
                info.coercion_range = Some(span);
            }
            self.prov.insert(key, info);
        }
    }

    /// Apply the registry-declared [`ByteArrayEffect`] of a resolved form to
    /// the value assigned at `key`: a case-fold warns and marks it damaged, a
    /// transparent op propagates the operand's provenance unchanged, a coercing
    /// op marks it damaged, and the rest are inert in an assignment.
    fn apply_byte_array_effect(
        &mut self,
        ce: &CmdEffect,
        key: ValueKey,
        span: Span,
        nm: &str,
        operand: Option<ByteProvInfo>,
    ) {
        match ce.effect {
            // Case-folding reinterprets the bytes as Unicode code points,
            // mangling every byte >= 0x80 directly (with or without a sink).
            ByteArrayEffect::CaseFolds => {
                if let Some(op) = operand {
                    let msg = format!(
                        "Byte-array corruption: '{label}' on binary data from {src} \
                         reinterprets bytes as Unicode characters, mangling every byte \
                         >= 0x80 (S110)",
                        label = ce.label,
                        src = op.source_label,
                    );
                    self.warnings.push(byte_warning(span, nm, &op, msg));
                    self.prov.insert(
                        key,
                        ByteProvInfo::damaged(&op, Some(span), ce.label.clone()),
                    );
                }
            }
            // Transparent ops keep the byte-array representation, so
            // provenance passes through unchanged — a binary operand stays
            // binary (byte-exact at a sink), an already-damaged operand stays
            // damaged.
            ByteArrayEffect::Transparent => {
                if let Some(op) = operand {
                    self.prov.insert(key, op);
                }
            }
            // Coercing string-builders derive a character string from a
            // (possibly binary) operand; a byte sink then re-encodes it.
            ByteArrayEffect::Coerces => {
                if let Some(derived) = operand {
                    self.prov.insert(
                        key,
                        ByteProvInfo::damaged(&derived, Some(span), ce.label.clone()),
                    );
                }
            }
            // Inert in an assignment: not a value transform (`None`), an
            // in-place statement-level fix (`Rebinarifies`), or dispatched by
            // the caller before this point (`Encodes`).
            ByteArrayEffect::None
            | ByteArrayEffect::Rebinarifies { .. }
            | ByteArrayEffect::Encodes => {}
        }
    }

    /// Transfer function for `set name [expr …]`. Any binary/damaged use makes
    /// the result DAMAGED.
    fn track_assign_expr(
        &mut self,
        name: &str,
        span: Span,
        defs: &HashMap<Symbol, u32>,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
    ) {
        let nm = tcl_syntax::naming::split_element_ref(name).map_or(name, |(root, _)| root);
        let Some(sym) = ssa.symbol(nm) else {
            return;
        };
        let Some(&ver) = defs.get(&sym) else {
            return;
        };
        let joined = join_prov(
            ssa.source_tokens()
                .into_iter()
                .flat_map(|tokens| {
                    tokens.facts.variable_accesses.iter().filter_map(|access| {
                        let read = ssa.read_reference(&access.source, &access.original_spelling)?;
                        self.prov.get(&(read.symbol, read.version?)).cloned()
                    })
                })
                .map(Some),
        );
        if let Some(joined) = joined {
            self.prov.insert(
                (sym, ver),
                ByteProvInfo::damaged(&joined, Some(span), "expr".to_owned()),
            );
        }
    }

    /// Transfer function for a command call: a re-binarifier (`binary scan
    /// $v …`) restores its value operand's binary provenance in place; a
    /// read-modify-write coercer (`append v …`) damages its target variable;
    /// `<proto>::payload replace` is the byte sink. Each classification is
    /// registry data.
    fn track_call(
        &mut self,
        span: Span,
        defs: &HashMap<Symbol, u32>,
        uses: &HashMap<Symbol, u32>,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
    ) {
        let Some(invocation) = self.selected_invocation(ssa) else {
            return;
        };
        if let Some(assignment) = invocation.value_assignment() {
            self.track_stored_value(&assignment.name, &assignment.value, span, defs, ssa);
            return;
        }
        let ce = CmdEffect::selected(&invocation);
        let words = &invocation.effective_words().words;

        if self.track_encoder(span, &invocation, ssa) {
            return;
        }

        // A re-binarifier reads its value operand *as bytes*, re-installing
        // the byte-array rep in place (the documented fix) and clearing
        // DAMAGED. (`binary format … $v` is deliberately not stamped: which
        // args its cursors read as bytes depends on the format string, so a
        // damaged operand conservatively stays damaged.)
        if let ByteArrayEffect::Rebinarifies { value_arg } = ce.effect {
            if let Some(word) = words.get(ce.operand_start + usize::from(value_arg) + 1)
                && let Some(read) = ssa.read_word(word)
                && let Some(version) = read.version
                && let Some(old) = self.prov.get(&(read.symbol, version)).cloned()
            {
                self.prov.insert(
                    (read.symbol, version),
                    ByteProvInfo::binary(old.source_range, old.source_label),
                );
            }
            return;
        }

        // A read-modify-write string builder (`append v …`) coerces its
        // target variable to a character string when either the old target
        // value or an appended operand carries binary data. Selection is spec
        // data: a corrupting command-level effect on a command that
        // reads-then-writes the variable it assigns.
        if ce.effect.corrupts()
            && invocation.reads_before_write()
            && let Some((var_idx, _)) = invocation
                .operand_roles()
                .iter()
                .find(|(_, role)| *role == tcl_registry::ArgRole::VarWrite)
        {
            let var_idx = usize::from(*var_idx) + ce.operand_start;
            let Some(target) = invocation.argument_literal(var_idx) else {
                return;
            };
            let Some(target_sym) = ssa.symbol(
                tcl_syntax::naming::split_element_ref(&target)
                    .map_or(target.as_str(), |(root, _)| root),
            ) else {
                return;
            };
            if let Some(&new_ver) = defs.get(&target_sym) {
                let old = self
                    .prov
                    .get(&(target_sym, uses.get(&target_sym).copied().unwrap_or(0)))
                    .cloned();
                let operand = join_prov(
                    std::iter::once(old).chain(
                        words[var_idx + 2..]
                            .iter()
                            .map(|word| self.arg_byte_prov(word, ssa, 0)),
                    ),
                );
                if let Some(op) = operand {
                    self.prov.insert(
                        (target_sym, new_ver),
                        ByteProvInfo::damaged(&op, Some(span), ce.label),
                    );
                }
            }
            return;
        }

        self.track_payload_sink(span, &invocation, ssa);
    }

    /// Encoding reads the data even when its result is discarded.
    fn track_encoder(
        &mut self,
        span: Span,
        invocation: &NormalRepresentationInvocation,
        source: tcl_lowering::ssa::SsaSourceView<'_>,
    ) -> bool {
        if invocation.byte_array_effect() != ByteArrayEffect::Encodes {
            return false;
        }
        if let Some(operand) = self.operand_prov(invocation, source, 0) {
            self.warnings.push(byte_warning(
                span,
                "",
                &operand,
                format!(
                    "Byte-array corruption: '{}' on binary data from {} double-encodes it — \
                     the bytes are reinterpreted as characters and re-encoded. Decode with \
                     'encoding convertfrom' or keep it a byte array (S110)",
                    invocation.diagnostic_label(),
                    operand.source_label
                ),
            ));
        }
        true
    }

    /// Check the descriptor-selected payload value at its positioned read.
    fn track_payload_sink(
        &mut self,
        span: Span,
        invocation: &NormalRepresentationInvocation,
        ssa: tcl_lowering::ssa::SsaSourceView<'_>,
    ) {
        let command = invocation.diagnostic_command();
        let words = &invocation.effective_words().words;
        if let Some(layout) = invocation.byte_array_payload()
            && let Some(data_idx) = payload_data_index(layout, invocation)
        {
            let Some(data_word) = words.get(data_idx + 1) else {
                return;
            };
            let info = self.arg_byte_prov(data_word, ssa, 0);
            if let Some(info) = info.filter(|i| i.state == ByteProv::Damaged) {
                let data_arg = data_word
                    .sole_variable_substitution()
                    .map_or("", |(spelling, _)| spelling)
                    .trim();
                let data_var = if data_word.sole_variable_substitution().is_some() {
                    tcl_syntax::naming::variable_reference_root_bytes(
                        data_arg.as_bytes(),
                        self.context.config(),
                    )
                    .ok()
                    .flatten()
                    .and_then(|root| std::str::from_utf8(root).ok())
                    .unwrap_or_default()
                    .to_owned()
                } else {
                    String::new()
                };
                let coercion = if info.coercion_label.is_empty() {
                    "string operations"
                } else {
                    &info.coercion_label
                };
                let hint_var = if data_var.is_empty() {
                    "data"
                } else {
                    &data_var
                };
                let msg = format!(
                    "Byte-array corruption: '{command} {sink}' writes binary data from \
                     {label} that was modified as a character string ({coercion}); every byte \
                     >= 0x80 will be re-encoded. Re-binarify the value first, e.g. \
                     'binary scan ${hint_var} c* -' (S110)",
                    sink = BytePayloadSpec::REPLACE_SUB,
                    label = info.source_label,
                );
                self.warnings
                    .push(byte_warning(span, &data_var, &info, msg));
            }
        }
    }
}

/// Byte-array shimmer warnings for one function under the caller's value facts.
#[must_use]
pub(super) fn find_byte_array_warnings_with_context(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    sccp: &tcl_analysis::sccp::SccpResult,
    context: super::ShimmerContext<'_>,
    payload_layouts: &HashMap<&'static str, BytePayloadSpec, impl std::hash::BuildHasher>,
) -> Vec<ShimmerWarning> {
    ByteCorruption::new(context, &sccp.folded_types, payload_layouts).run(
        cfg,
        ssa,
        &sccp.executable_blocks,
    )
}
