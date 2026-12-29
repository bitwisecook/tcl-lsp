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

//! `ttk::label` command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::InterpState,
    writes: true,
    ..SideEffect::DEFAULT
}];

const OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-text",
        value: OptionValue::value("string"),
        detail: "Text to display in the label.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-textangle",
        value: OptionValue::value("degrees"),
        detail: "Anticlockwise rotation of the displayed text in degrees (Tk 9.1+).",
        lifecycle: Lifecycle::introduced_in("9.1"),
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-textvariable",
        value: OptionValue::global_var_name(),
        detail: "Variable whose value is used as the label text.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-image",
        value: OptionValue::value("imageName"),
        detail: "Image to display in the label.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-compound",
        value: OptionValue::value("compoundType"),
        detail: "How to display image relative to text.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-width",
        value: OptionValue::value("width"),
        detail: "Desired width of the label.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-anchor",
        value: OptionValue::enumerated_by_prefix(super::common::ANCHOR, "anchor"),
        detail: "How the text or image is positioned within the widget.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-justify",
        value: OptionValue::enumerated_by_prefix(super::common::JUSTIFY, "justify"),
        detail: "How to justify multiple lines of text.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-wraplength",
        value: OptionValue::value("length"),
        detail: "Maximum line length for word wrapping.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-style",
        value: OptionValue::value("style"),
        detail: "Style to use for the widget.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-class",
        value: OptionValue::value("className"),
        detail: "Widget class name for option-database lookups.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-cursor",
        value: OptionValue::value("cursor"),
        detail: "Cursor to display when the pointer is over the widget.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-takefocus",
        value: OptionValue::value("focusSpec"),
        detail: "Whether the widget accepts focus during keyboard traversal.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-padding",
        value: OptionValue::value("padSpec"),
        detail: "Internal padding around the widget content.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-underline",
        value: OptionValue::value("index"),
        detail: "Index of the character to underline for mnemonic activation.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-relief",
        value: OptionValue::enumerated_by_prefix(super::common::RELIEF, "relief"),
        detail: "Border relief style for the label.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-font",
        value: OptionValue::value("font"),
        detail: "Font to use for the label text.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-foreground",
        value: OptionValue::value("colour"),
        detail: "Foreground colour for the label text.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-background",
        value: OptionValue::value("colour"),
        detail: "Background colour for the label.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-borderwidth",
        value: OptionValue::value("width"),
        detail: "Width of the border.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-state",
        value: OptionValue::value("stateSpec"),
        detail: "Widget state (normal or disabled).",
        ..OptionSpec::DEFAULT
    },
];

super::common::ttk_widget_class!(SUBCOMMANDS, CLASS, "ttk::label",);

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "ttk::label pathName ?options?",
    ..FormSpec::DEFAULT
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "ttk::label",
        surface: Some(SpecSurface::TK_AND_TCL),
        arity: Arity::at_least(1),
        hover: Some(HoverSnippet {
            summary: "Create and manipulate a themed label widget.",
            synopsis: &["ttk::label pathName ?options?"],
            snippet: "",
            source: "Tk man page ttk_label.n",
            examples: "",
            return_value: "",
        }),
        required_package: Some("Tk"),
        lifecycle: Lifecycle::introduced_in("8.5"),
        warn_missing_import: false,
        forms: FORMS,
        options: OPTIONS,
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        subcommands: SUBCOMMANDS,
        object_class: Some(&CLASS),
        creates_instance_at: Some(0),
        return_type: Some(tcl_registry::TclType::Object),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::state_transition::command_binding::CREATES_WIDGET,
        ),
        native_result: Some(
            tcl_registry::native_result::NativeResultContract::FreshArgumentString { at: 0 },
        ),
        ..CommandSpec::DEFAULT
    }
}
