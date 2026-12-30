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

//! `when` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::prelude::*;

/// Dynamic arg-role resolver for `when EVENT ?priority? { body }`.
///
/// The last argument is always the event-handler body.  The
/// optional `priority` token sits between `EVENT` and `BODY`.
fn when_arg_roles(argument_count: usize) -> Vec<(u8, ArgRole)> {
    if argument_count >= 2
        && let Ok(idx) = u8::try_from(argument_count - 1)
    {
        return vec![(idx, ArgRole::Body)];
    }
    Vec::new()
}

/// Keyword tail values: `priority` / `timing` after the event name.
const WHEN_KEYWORD_VALUES: &[ArgValue] = &[
    ArgValue {
        value: "priority",
        detail: "Declare handler priority.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "timing",
        detail: "Enable/disable timing metrics for this handler.",
        ..ArgValue::DEFAULT
    },
];

/// Timing values completion offers after the `timing` keyword: `enable` /
/// `disable`, the spellings this command's documentation
/// (<https://clouddocs.f5.com/api/irules/when.html>, quoted in the hover
/// synopsis below as `when EVENT timing enable|disable { body }`) writes. The
/// declaration layout still accepts every documented spelling
/// ([`tcl_registry::events::IRULES_TIMING_SPELLINGS`], `on`/`off` included); only
/// these are offered.
const WHEN_TIMING_VALUES: &[ArgValue] = &[
    ArgValue {
        value: "enable",
        detail: "Enable timing metrics for this handler.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "disable",
        detail: "Disable timing metrics for this handler.",
        ..ArgValue::DEFAULT
    },
];

pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "when",
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::NORMAL_OR_ERROR,
        ),
        traits: Traits::LANGUAGE_KEYWORD
            .union(Traits::IS_EVENT_HANDLER)
            .union(Traits::IRULES_TOP_LEVEL_ONLY)
            // Registering a handler stores its body for the dispatcher to
            // run on a later event; nothing in it executes at this call.
            .union(Traits::DEFERS_BODY)
            // Each firing runs the body in a frame of its own, the event's.
            .union(Traits::BODY_RUNS_IN_OWN_FRAME),
        surface: Some(SpecSurface::IRULES),
        event_handler_priority: Some(BIGIP_EVENT_HANDLER_PRIORITY),
        arity: Arity::new(2, 6),
        arg_role_count_resolver: Some(when_arg_roles),
        arg_role_resolver_roles: &[ArgRole::Body],
        // The event name (argument 0) is the handler's outline entry: an
        // iRule's structure *is* its `when` blocks, so the outline, the
        // breadcrumb bar and workspace symbols list them the way they list a
        // `proc`.  Declared as registry data, so the document-symbol provider
        // discovers it generically rather than matching on the command name.
        defines_symbol: Some(SymbolDef::new(0, DefinedSymbolKind::Event)),
        lowering_hook: Some(LoweringHookId::When),
        // iRules event handler bodies run in the event
        // dispatcher's frame — separate from the top-level rule
        // file's evaluation context.
        body_kind: BodyKind::Structural,
        hover: Some(HoverSnippet {
            summary: "Declare an iRules event handler block.",
            synopsis: &[
                "when EVENT { body }",
                "when EVENT priority N { body }",
                "when EVENT timing enable|disable { body }",
            ],
            snippet: "`body` runs whenever the specified BIG-IP event fires.",
            source: "https://clouddocs.f5.com/api/irules/when.html",
            examples: "",
            return_value: "",
        }),
        forms: &[
            FormSpec {
                synopsis: "when EVENT { body }",
                ..FormSpec::DEFAULT
            },
            FormSpec {
                synopsis: "when EVENT priority N { body }",
                ..FormSpec::DEFAULT
            },
        ],
        // The clause vocabulary of the declaration layout: argument 1 holds
        // the clause keywords and argument 2 the timing values (the value
        // position of a leading `timing` clause). Which of them a given
        // position takes — each clause keyword at most once, in either order,
        // a timing value only after `timing` — is the registry's
        // `irules_event_declaration_slot`, not a per-index table.  Event-name
        // completion at index 0 is handled via `Traits::IS_EVENT_HANDLER`.
        arg_values: &[(1, WHEN_KEYWORD_VALUES), (2, WHEN_TIMING_VALUES)],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::InterpState,
            writes: true,
            connection_side: ConnectionSide::Global,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}
