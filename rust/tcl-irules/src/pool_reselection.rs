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

//! Prove selection and reselection shapes around a pinned pool member.

use std::collections::HashMap;
use std::net::Ipv4Addr;

use tcl_binding::realm::{CommandBindingRealm, document_realm_bindings};
use tcl_expr::ast::{BinOp, ExprNode};
use tcl_expr::expr::parser::parse_expr_for_profile;
use tcl_lexer::{LexerConfig, Span, TokenType, word_span_at};
use tcl_registry::events::{
    IrulesPoolSelection, closed_braced_argument_words,
    top_level_when_handlers_with_registry_and_head_resolver,
};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::model::SpecKey;
use tcl_registry::{CommandRegistry, CommandSpec};
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

use crate::retry_reentry::{braced_content, is_simple_local};

mod queued;

/// A source-pinned member and the command that can reselect it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedReselectionSite {
    /// Fully qualified BIG-IP pool path.
    pub pool: String,
    /// Pinned IPv4 address.
    pub address: Ipv4Addr,
    /// Pinned member port.
    pub port: u16,
    /// Exact source span of the reselection command head.
    pub reselect: Span,
}

/// A read of the failed member before the requested replacement is selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedReselectionSite {
    /// Pool of the failed member that remains active in the handler.
    pub pool: String,
    /// Pool requested by the queued reselection.
    pub queued_pool: String,
    /// Address of the selected member before reselection.
    pub address: Ipv4Addr,
    /// Address of the requested replacement member.
    pub queued_address: Ipv4Addr,
    /// Port of the failed member that remains selected in the handler.
    pub active_port: u16,
    /// Port of the requested replacement member.
    pub queued_port: u16,
    /// Exact source span of the selected-member read's command head.
    pub read: Span,
}

/// Source evidence for one of the measured reselection cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoolReselectionSite {
    /// A bare reselection of the pinned member.
    Bare(PinnedReselectionSite),
    /// An active-member read used to test for a queued replacement.
    QueuedRead(QueuedReselectionSite),
}

/// Find a literal member pin in `HTTP_REQUEST` and a bare reselection in `LB_FAILED`.
/// The caller establishes the measured deployment and configured pool membership.
#[must_use]
pub fn pinned_reselection_site(
    source: &str,
    registry: &CommandRegistry,
) -> Option<PinnedReselectionSite> {
    match pool_reselection_site(source, registry)? {
        PoolReselectionSite::Bare(site) => Some(site),
        PoolReselectionSite::QueuedRead(_) => None,
    }
}

/// Find evidence for bare reselection or for comparing the active member to a queued one.
/// The caller establishes the measured deployment and configured pool membership.
#[must_use]
pub fn pool_reselection_site(
    source: &str,
    registry: &CommandRegistry,
) -> Option<PoolReselectionSite> {
    let config = crate::irules_lexer_config();
    if source.contains('\\') || tcl_lexer::first_parse_cut(source, config).is_some() {
        return None;
    }
    let top = segment_commands_with_offset_and_config(source, 0, config);
    if !(2..=4).contains(&top.len()) {
        return None;
    }
    let realm = document_realm_bindings(source, crate::irules_profile(), registry.into());
    let proof = Proof {
        source,
        registry,
        realm: &realm,
        config,
    };
    for command in &top {
        if command.args().len() != 2 || bare_word(source, command, 1).is_none() {
            return None;
        }
        let (spec, _) = proof.direct_spec(command)?;
        if spec.lowering_hook != Some(LoweringHookId::When) {
            return None;
        }
    }
    let handlers =
        top_level_when_handlers_with_registry_and_head_resolver(source, registry, &realm);
    if handlers.len() != top.len() {
        return None;
    }
    let mut member = None;
    let mut failure_span = None;
    for handler in &handlers {
        if handler.event == "LB_FAILED" {
            if failure_span.is_some() {
                return None;
            }
            failure_span = Some(handler.body_span);
            continue;
        }
        // iRules locals can survive other events and requests. A comparison
        // needs a value established in this invocation of this handler.
        let commands = proof.commands(handler.body_span)?;
        let effect = proof.body(&commands, &mut HashMap::new(), true)?;
        match (handler.event.as_str(), effect) {
            ("HTTP_REQUEST", Selection::Pin(pin)) if member.is_none() => member = Some(pin),
            ("CLIENT_ACCEPTED" | "LB_SELECTED", Selection::Neutral) => {}
            _ => return None,
        }
    }
    let member = member?;
    let failure = proof.failure(failure_span?, &member)?;
    let Pin {
        pool,
        address,
        port,
    } = member;
    match failure {
        Failure::Bare(reselect) => Some(PoolReselectionSite::Bare(PinnedReselectionSite {
            pool: pool.to_owned(),
            address,
            port,
            reselect,
        })),
        Failure::Queued { target, read } => {
            // Measured tuple transitions: same address with a changed port
            // (including a different pool), or same pool with a changed
            // address and the same port. Reject any unmeasured field mix.
            let same_address_changed_port = target.address == address && target.port != port;
            let same_pool_changed_address_same_port =
                target.pool == pool && target.address != address && target.port == port;
            (same_address_changed_port || same_pool_changed_address_same_port).then(|| {
                PoolReselectionSite::QueuedRead(QueuedReselectionSite {
                    pool: pool.to_owned(),
                    queued_pool: target.pool.to_owned(),
                    address,
                    queued_address: target.address,
                    active_port: port,
                    queued_port: target.port,
                    read,
                })
            })
        }
    }
}

type LocalIntegers<'a> = HashMap<&'a str, i32>;

struct Pin<'a> {
    pool: &'a str,
    address: Ipv4Addr,
    port: u16,
}

enum Selection<'a> {
    Neutral,
    Pin(Pin<'a>),
    Reselect(Span),
}

enum Failure<'a> {
    Bare(Span),
    Queued { target: Pin<'a>, read: Span },
}

struct Proof<'a, 'r> {
    source: &'a str,
    registry: &'r CommandRegistry,
    realm: &'r CommandBindingRealm,
    config: LexerConfig,
}

impl<'a> Proof<'a, '_> {
    fn failure(&self, span: Span, active: &Pin<'_>) -> Option<Failure<'a>> {
        let commands = self.commands(span)?;
        if let Some(queued) = self.queued_read(&commands, active) {
            return Some(queued);
        }
        match self.body(&commands, &mut HashMap::new(), true)? {
            Selection::Reselect(reselect) => Some(Failure::Bare(reselect)),
            _ => None,
        }
    }

    fn commands(&self, span: Span) -> Option<Vec<SegmentedCommand>> {
        let body = self.source.get(span.as_range())?;
        let config = self.config.nested();
        tcl_lexer::first_parse_cut(body, config)
            .is_none()
            .then(|| segment_commands_with_offset_and_config(body, span.start(), config))
    }

    fn body(
        &self,
        commands: &[SegmentedCommand],
        locals: &mut LocalIntegers<'a>,
        allow_guard: bool,
    ) -> Option<Selection<'a>> {
        let mut selection = Selection::Neutral;
        for command in commands {
            let (spec, head) = self.direct_spec(command)?;
            let effect = match spec.lowering_hook {
                Some(LoweringHookId::Set) => self.assignment(command, locals)?,
                Some(LoweringHookId::If) if allow_guard => self.guard(command, locals)?,
                Some(LoweringHookId::Catch) => {
                    Selection::Reselect(self.caught_reselection(command)?)
                }
                _ => self.selection(command, spec, head)?,
            };
            if matches!(effect, Selection::Reselect(_)) {
                locals.clear();
            }
            if !matches!(effect, Selection::Neutral) {
                if !matches!(selection, Selection::Neutral) {
                    return None;
                }
                selection = effect;
            }
        }
        Some(selection)
    }

    fn selection(
        &self,
        command: &SegmentedCommand,
        spec: &CommandSpec,
        head: Span,
    ) -> Option<Selection<'a>> {
        if let Some(span) = bare_reselection(spec, command, head) {
            return Some(Selection::Reselect(span));
        }
        let IrulesPoolSelection::SelectPool { member_selector } = spec.irules_pool_selection?
        else {
            return None;
        };
        let [_, _, _, _] = command.args() else {
            return None;
        };
        self.member(command, 1, member_selector).map(Selection::Pin)
    }

    fn member(
        &self,
        command: &SegmentedCommand,
        pool_index: usize,
        selector: &str,
    ) -> Option<Pin<'a>> {
        let pool = bare_word(self.source, command, pool_index)?;
        if !absolute_pool_path(pool) || bare_word(self.source, command, pool_index + 1)? != selector
        {
            return None;
        }
        let address = bare_word(self.source, command, pool_index + 2)?
            .parse()
            .ok()?;
        let port_word = bare_word(self.source, command, pool_index + 3)?;
        let port: u16 = port_word.parse().ok()?;
        if port == 0 || port.to_string() != port_word {
            return None;
        }
        Some(Pin {
            pool,
            address,
            port,
        })
    }

    fn assignment(
        &self,
        command: &SegmentedCommand,
        locals: &mut LocalIntegers<'a>,
    ) -> Option<Selection<'a>> {
        let [_, value] = command.arg_tokens() else {
            return None;
        };
        let name = self.scalar_name(command, 1)?;
        if command.arg_single_token() != [true, true] {
            return None;
        }
        if value.kind == TokenType::Cmd && !value.in_quote {
            let nested = self.substitution(word_span_at(self.source, value.span))?;
            return self.caught_reselection(&nested).map(Selection::Reselect);
        }
        if !matches!(value.kind, TokenType::Esc | TokenType::Str) {
            return None;
        }
        locals.remove(name);
        if let Some(value) = command
            .args()
            .get(1)
            .and_then(|word| canonical_integer(word))
        {
            locals.insert(name, value);
        }
        Some(Selection::Neutral)
    }

    fn guard(
        &self,
        command: &SegmentedCommand,
        locals: &mut LocalIntegers<'a>,
    ) -> Option<Selection<'a>> {
        let (condition, body) = self.braced_if(command)?;
        let condition = self.source.get(condition.as_range())?;
        let ExprNode::Binary {
            op: op @ (BinOp::Eq | BinOp::Ne),
            left,
            right,
        } = parse_expr_for_profile(condition, self.registry.profile())
        else {
            return None;
        };
        let ExprNode::Var { name, text, .. } = left.as_ref() else {
            return None;
        };
        let ExprNode::Literal { text: compared, .. } = right.as_ref() else {
            return None;
        };
        if text.strip_prefix('$') != Some(name.as_str()) {
            return None;
        }
        let equal = *locals.get(name.as_str())? == canonical_integer(compared)?;
        if equal == (op == BinOp::Eq) {
            self.body(&self.commands(body)?, locals, false)
        } else {
            Some(Selection::Neutral)
        }
    }

    fn braced_if(&self, command: &SegmentedCommand) -> Option<(Span, Span)> {
        let [condition, body] = command.arg_tokens() else {
            return None;
        };
        let closed = closed_braced_argument_words(
            self.source,
            command.arg_tokens(),
            command.arg_single_token(),
        )?;
        if closed.as_slice() != [true, true] {
            return None;
        }
        Some((
            braced_content(self.source, condition)?,
            braced_content(self.source, body)?,
        ))
    }

    fn substitution(&self, span: Span) -> Option<SegmentedCommand> {
        let written = self.source.get(span.as_range())?;
        if !(written.starts_with('[') && written.ends_with(']')) {
            return None;
        }
        let inner = Span::new(span.start().checked_add(1)?, span.end().checked_sub(1)?);
        let [command]: [_; 1] = self.commands(inner)?.try_into().ok()?;
        Some(command)
    }

    fn caught_reselection(&self, command: &SegmentedCommand) -> Option<Span> {
        let nested = self.caught_command(command)?;
        let (spec, head) = self.direct_spec(&nested)?;
        bare_reselection(spec, &nested, head)
    }

    fn caught_command(&self, command: &SegmentedCommand) -> Option<SegmentedCommand> {
        let (spec, _) = self.direct_spec(command)?;
        if spec.lowering_hook != Some(LoweringHookId::Catch) {
            return None;
        }
        let script = match command.arg_tokens() {
            [script] => script,
            [script, _] if self.scalar_name(command, 2).is_some() => script,
            _ => return None,
        };
        let closed = closed_braced_argument_words(
            self.source,
            command.arg_tokens(),
            command.arg_single_token(),
        )?;
        if closed.first() != Some(&true) {
            return None;
        }
        let [nested]: [_; 1] = self
            .commands(braced_content(self.source, script)?)?
            .try_into()
            .ok()?;
        Some(nested)
    }

    fn scalar_name(&self, command: &SegmentedCommand, index: usize) -> Option<&'a str> {
        let name = bare_word(self.source, command, index)?;
        is_simple_local(name).then_some(name)
    }

    fn direct_spec(&self, command: &SegmentedCommand) -> Option<(&'static CommandSpec, Span)> {
        if command.is_partial || command.expand_word.is_some() {
            return None;
        }
        let head = bare_word(self.source, command, 0)?;
        let span = command.argv.first()?.span;
        let spec = self.registry.get(head)?;
        let resolved = self
            .registry
            .get(self.realm.head_words(head, span.start()).resolved)?;
        (SpecKey::new(spec) == SpecKey::new(resolved)).then_some((spec, span))
    }
}

fn bare_word<'a>(source: &'a str, command: &SegmentedCommand, index: usize) -> Option<&'a str> {
    let token = command.argv.get(index)?;
    if command.single_token_word.get(index) != Some(&true)
        || token.content_offset != 0
        || token.in_quote
        || !matches!(token.kind, TokenType::Esc | TokenType::Str)
    {
        return None;
    }
    let word = source.get(token.span.as_range())?;
    (command.texts.get(index)?.as_str() == word).then_some(word)
}

fn canonical_integer(word: &str) -> Option<i32> {
    let value: i32 = word.parse().ok()?;
    (value.to_string() == word).then_some(value)
}

fn absolute_pool_path(path: &str) -> bool {
    let Some(path) = path.strip_prefix('/') else {
        return false;
    };
    path.contains('/')
        && path.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        })
}

fn bare_reselection(spec: &CommandSpec, command: &SegmentedCommand, head: Span) -> Option<Span> {
    (matches!(
        spec.irules_pool_selection,
        Some(IrulesPoolSelection::Reselect { .. })
    ) && command.args().is_empty())
    .then_some(head)
}
