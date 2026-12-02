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

//! `tk` command specifications.

#![allow(non_snake_case)]

mod bell;
mod bind;
mod button;
mod canvas;
mod checkbutton;
mod clipboard;
mod common;
mod console;
mod destroy;
mod entry;
mod event;
mod focus;
mod font;
mod frame;
mod geometry;
mod grab;
mod grid;
mod image;
mod label;
mod labelframe;
mod listbox;
mod lower;
mod menu;
mod menubutton;
mod message;
mod option;
mod pack;
mod panedwindow;
mod place;
mod radiobutton;
mod raise;
mod scale;
mod scrollbar;
mod selection;
mod send;
mod spinbox;
mod text;
mod tk_choosecolor;
mod tk_choosedirectory;
mod tk_cmd;
mod tk_extra_cmds;
mod tk_getopenfile;
mod tk_getsavefile;
mod tk_messagebox;
mod tk_popup;
mod tkwait;
mod toplevel;
mod ttk__button;
mod ttk__combobox;
mod ttk__entry;
mod ttk__frame;
mod ttk__label;
mod ttk__labelframe;
mod ttk__notebook;
mod ttk__progressbar;
mod ttk__scale;
mod ttk__scrollbar;
mod ttk__separator;
mod ttk__sizegrip;
mod ttk__style;
mod ttk__toggleswitch;
mod ttk__treeview;
mod ttk_extra;
mod winfo;
mod wm;

use tcl_registry::spec::CommandSpec;

/// Classic widget constructors exported in the `::tk` namespace from Tk 8.5.
///
/// Tk installs these as real command names alongside the historical global
/// constructors (see `TkCreateXEventSource`'s command table in
/// `generic/tkWindow.c`).  Keep the mapping as registry data so every consumer
/// resolves the aliases without a command-name branch of its own.
const TK_NAMESPACED_CLASSIC_ALIASES: &[(&str, &str)] = &[
    ("tk::button", "button"),
    ("tk::canvas", "canvas"),
    ("tk::checkbutton", "checkbutton"),
    ("tk::entry", "entry"),
    ("tk::frame", "frame"),
    ("tk::label", "label"),
    ("tk::labelframe", "labelframe"),
    ("tk::listbox", "listbox"),
    ("tk::menubutton", "menubutton"),
    ("tk::message", "message"),
    ("tk::panedwindow", "panedwindow"),
    ("tk::radiobutton", "radiobutton"),
    ("tk::scale", "scale"),
    ("tk::scrollbar", "scrollbar"),
    ("tk::spinbox", "spinbox"),
    ("tk::text", "text"),
    ("tk::toplevel", "toplevel"),
];

/// Return all `tk` command specifications.
#[must_use]
pub fn tk_command_specs() -> Vec<CommandSpec> {
    let mut specs = tk_command_specs_raw();
    specs.extend(ttk_extra::specs());
    specs.extend(tk_extra_cmds::specs());
    specs.extend(console::specs());
    let aliases: Vec<_> = TK_NAMESPACED_CLASSIC_ALIASES
        .iter()
        .map(|&(alias, canonical)| {
            let mut spec = specs
                .iter()
                .find(|spec| spec.name == canonical)
                .unwrap_or_else(|| panic!("Tk alias source `{canonical}` is registered"))
                .clone();
            spec.name = alias;
            spec.lifecycle.introduced = Some("8.5");
            spec
        })
        .collect();
    specs.extend(aliases);
    // The themed-widget set (`ttk::*`) was introduced with Tk 8.5.  Stamp the
    // package lifecycle here rather than in every ttk spec file so the gate
    // stays in one place.
    for spec in &mut specs {
        if spec.lifecycle.introduced.is_none() && spec.name.starts_with("ttk::") {
            spec.lifecycle.introduced = Some("8.5");
        }
    }
    specs
}

fn tk_command_specs_raw() -> Vec<CommandSpec> {
    vec![
        bell::spec(),
        bind::spec(),
        button::spec(),
        canvas::spec(),
        checkbutton::spec(),
        clipboard::spec(),
        destroy::spec(),
        entry::spec(),
        event::spec(),
        focus::spec(),
        font::spec(),
        frame::spec(),
        grab::spec(),
        grid::spec(),
        image::spec(),
        label::spec(),
        labelframe::spec(),
        listbox::spec(),
        lower::spec(),
        menu::spec(),
        menubutton::spec(),
        message::spec(),
        option::spec(),
        pack::spec(),
        panedwindow::spec(),
        place::spec(),
        radiobutton::spec(),
        raise::spec(),
        scale::spec(),
        scrollbar::spec(),
        selection::spec(),
        send::spec(),
        spinbox::spec(),
        text::spec(),
        tkwait::spec(),
        tk_cmd::spec(),
        tk_choosecolor::spec(),
        tk_choosedirectory::spec(),
        tk_getopenfile::spec(),
        tk_getsavefile::spec(),
        tk_messagebox::spec(),
        tk_popup::spec(),
        toplevel::spec(),
        ttk__button::spec(),
        ttk__combobox::spec(),
        ttk__entry::spec(),
        ttk__frame::spec(),
        ttk__label::spec(),
        ttk__labelframe::spec(),
        ttk__notebook::spec(),
        ttk__progressbar::spec(),
        ttk__scale::spec(),
        ttk__separator::spec(),
        ttk__scrollbar::spec(),
        ttk__sizegrip::spec(),
        ttk__style::spec(),
        ttk__treeview::spec(),
        ttk__toggleswitch::spec(),
        winfo::spec(),
        wm::spec(),
    ]
}

/// The `tk` command surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "tk",
    label: "Tk",
    blurb: "Tk's widgets, geometry managers, and window-system commands.",
    source_dir: "rust/tcl-lib-tk/src",
    specs: tcl_registry::SpecSource::Built(tk_command_specs),
    placement: tcl_registry::Placement::BaseLayer(tcl_dialect::model::SurfaceLayer::Package("Tk")),
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
