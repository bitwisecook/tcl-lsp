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

//! Interactive `tcl explore --tui` shell (feature `tui`).
//!
//! A thin presentation layer over the shared pipeline + serialiser + the
//! `tcl-explorer` `view_tree` model: a sidebar of views, an expandable
//! tree of the selected view, and a detail panel for the highlighted node
//! — the same `ViewNode` forest the GUI renders. Keys: ↑/↓ move the tree
//! cursor, ←/→ (or Tab) switch view, Enter/Space expand/collapse, q quit.
//!
//! The navigation/flatten logic ([`App`]) is pure and unit-tested; only
//! [`run`] touches the terminal.

use std::io::Write as _;

use ratatui::Terminal;
use ratatui::backend::TerminaBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::termina::escape::csi::{self, Csi};
use ratatui::termina::event::{KeyCode, KeyEventKind};
use ratatui::termina::{Event, EventReader, PlatformTerminal, Terminal as _};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use serde_json::Value;

/// The concrete terminal type: a Ratatui terminal over the Termina backend.
pub(crate) type AppTerminal = Terminal<TerminaBackend<PlatformTerminal>>;

/// Build a private-mode CSI for the named [`csi::DecPrivateModeCode`].
macro_rules! dec_set {
    ($mode:ident) => {
        Csi::Mode(csi::Mode::SetDecPrivateMode(csi::DecPrivateMode::Code(
            csi::DecPrivateModeCode::$mode,
        )))
    };
}
macro_rules! dec_reset {
    ($mode:ident) => {
        Csi::Mode(csi::Mode::ResetDecPrivateMode(csi::DecPrivateMode::Code(
            csi::DecPrivateModeCode::$mode,
        )))
    };
}

use tcl_explorer::views::tree_view_ids;
use tcl_explorer::{ViewNode, build_view};

pub(crate) mod tree;
use tree::{Tree, view_node_at};

/// Explorer TUI state — pure; no terminal I/O.
struct App {
    data: Value,
    views: Vec<&'static str>,
    view_idx: usize,
    roots: Vec<ViewNode>,
    tree: Tree,
}

impl App {
    fn new(data: Value) -> Self {
        let views: Vec<_> = tree_view_ids().collect();
        // Open on `ir` — the IR is the most useful entry point into the views.
        let view_idx = views.iter().position(|v| *v == "ir").unwrap_or(0);
        let roots = build_view(views[view_idx], &data);
        Self {
            data,
            views,
            view_idx,
            roots,
            tree: Tree::default(),
        }
    }

    fn current_view(&self) -> &'static str {
        self.views[self.view_idx]
    }

    /// Switch to view `idx` (wrapping), rebuilding the forest and resetting
    /// the cursor/expansion.
    fn set_view(&mut self, idx: usize) {
        self.view_idx = idx % self.views.len();
        self.roots = build_view(self.current_view(), &self.data);
        self.tree.reset();
    }

    fn next_view(&mut self) {
        self.set_view(self.view_idx + 1);
    }

    fn prev_view(&mut self) {
        self.set_view((self.view_idx + self.views.len() - 1) % self.views.len());
    }

    fn move_cursor(&mut self, delta: isize) {
        self.tree.move_cursor(self.roots.as_slice(), delta);
    }

    fn toggle(&mut self) {
        self.tree.toggle(self.roots.as_slice());
    }

    fn current_detail(&self, path: Option<&[usize]>) -> &[(String, String)] {
        path.and_then(|path| view_node_at(&self.roots, path))
            .map_or(&[], |node| node.detail.as_slice())
    }
}

/// Run the interactive explorer over `source`/`dialect`.
pub fn run(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    optimisations: tcl_explorer::SemanticOptimisationConfig,
) -> anyhow::Result<()> {
    // `dialect.name`: `tcl_explorer::run_pipeline` is a documented by-name
    // boundary (it keys the registry cache off the spelling), so the resolved
    // profile is projected back to its canonical name here rather than the
    // explorer API being widened. Matches `commands::explore`.
    let data = tcl_explorer::serialise_result_with_optimisations(
        &tcl_explorer::run_pipeline(source, dialect.name),
        optimisations,
    );
    let mut app = App::new(data);

    let (mut terminal, events) = init_terminal()?;
    let result = event_loop(&mut terminal, &events, &mut app);
    // Restore the terminal even if the loop errored; the raw-mode reset happens
    // when the backend's `PlatformTerminal` drops.
    let restored = restore_terminal(&mut terminal);
    result.and(restored)
}

/// Enter raw mode + the alternate screen and build the Ratatui/Termina
/// terminal, returning it alongside the event reader.
pub(crate) fn init_terminal() -> anyhow::Result<(AppTerminal, EventReader)> {
    let mut output = PlatformTerminal::new()?;
    output.enter_raw_mode()?;
    // Alternate screen, hidden cursor — a full-screen navigation UI.
    write!(
        output,
        "{}{}",
        dec_set!(ClearAndEnableAlternateScreen),
        dec_reset!(ShowCursor)
    )?;
    output.flush()?;

    let events = output.event_reader();
    let terminal = Terminal::new(TerminaBackend::new(output))?;
    Ok((terminal, events))
}

/// Leave the alternate screen and restore the cursor (raw mode is reset on drop).
pub(crate) fn restore_terminal(terminal: &mut AppTerminal) -> anyhow::Result<()> {
    let backend = terminal.backend_mut();
    write!(
        backend,
        "{}{}",
        dec_reset!(ClearAndEnableAlternateScreen),
        dec_set!(ShowCursor)
    )?;
    backend.flush()?;
    Ok(())
}

fn event_loop(
    terminal: &mut AppTerminal,
    events: &EventReader,
    app: &mut App,
) -> anyhow::Result<()> {
    loop {
        terminal.draw(|frame| draw(frame, app))?;
        // Block until a key press (so shortcuts don't double-fire on release)
        // or a resize (which the next draw picks up).
        let event = events.read(|e| {
            matches!(e, Event::Key(k) if k.kind == KeyEventKind::Press)
                || matches!(e, Event::WindowResized(_))
        })?;
        if let Event::Key(key) = event {
            match key.code {
                KeyCode::Char('q') | KeyCode::Escape => return Ok(()),
                KeyCode::Up => app.move_cursor(-1),
                KeyCode::Down => app.move_cursor(1),
                KeyCode::Left => app.prev_view(),
                KeyCode::Right | KeyCode::Tab => app.next_view(),
                KeyCode::Enter | KeyCode::Char(' ') => app.toggle(),
                _ => {}
            }
        }
    }
}

fn draw(frame: &mut ratatui::Frame, app: &mut App) {
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(frame.area());
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(20), Constraint::Min(20)])
        .split(outer[0]);
    let right = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
        .split(cols[1]);

    // Sidebar: view list.
    let views: Vec<ListItem> = app.views.iter().map(|v| ListItem::new(*v)).collect();
    let mut vstate = ListState::default();
    vstate.select(Some(app.view_idx));
    frame.render_stateful_widget(
        List::new(views)
            .block(Block::default().borders(Borders::ALL).title("views"))
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED)),
        cols[0],
        &mut vstate,
    );

    let title = format!("{} ", app.current_view());
    let path = app.tree.draw(
        frame,
        right[0],
        app.roots.as_slice(),
        &title,
        Style::default(),
    );
    let detail = app.current_detail(path.as_deref());
    let lines: Vec<Line> = detail
        .iter()
        .map(|(k, v)| {
            Line::from(vec![
                Span::styled(
                    format!("{k:<16}"),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::raw(v.clone()),
            ])
        })
        .collect();
    frame.render_widget(
        Paragraph::new(lines).block(Block::default().borders(Borders::ALL).title("detail")),
        right[1],
    );

    frame.render_widget(
        Paragraph::new("↑/↓ move · ←/→ view · Enter/Space expand · q quit"),
        outer[1],
    );
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn app(src: &str) -> App {
        let data = tcl_explorer::serialise_result(&tcl_explorer::run_pipeline(src, "tcl8.6"));
        App::new(data)
    }

    /// `draw` is backend-agnostic, so render it into a [`TestBackend`] buffer
    /// (no terminal needed) and assert the chrome is present — a smoke test for
    /// the overall layout.
    #[test]
    fn draw_renders_chrome_into_test_backend() {
        let mut app = app("proc add {a b} { expr {$a + $b} }\nputs [add 1 2]");
        app.toggle(); // expand the IR root so the tree shows statements
        let mut terminal = Terminal::new(TestBackend::new(78, 20)).expect("test terminal");
        terminal.draw(|frame| draw(frame, &mut app)).expect("draw");
        let buf = terminal.backend().buffer();
        let text: String = buf
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(text.contains("views"), "sidebar title: {text}");
        assert!(text.contains("detail"), "detail panel: {text}");
        assert!(text.contains("expand"), "footer hint: {text}");
    }

    #[test]
    fn opens_on_ir_with_rows() {
        let a = app("set x 1");
        assert_eq!(a.current_view(), "ir");
        assert_eq!(a.tree.selected_path(a.roots.as_slice()), Some(vec![0]));
    }

    #[test]
    fn switching_views_wraps_and_rebuilds() {
        // Start from view 0 so the wrap-around arithmetic is unambiguous
        // regardless of which view `App::new` opens on.
        let mut a = app("set x 1");
        a.set_view(0);
        a.prev_view();
        assert_eq!(a.view_idx, a.views.len() - 1);
        a.next_view();
        assert_eq!(a.view_idx, 0);
    }

    #[test]
    fn expand_reveals_children() {
        // The IR view's top-level node has children (the statements).
        let mut a = app("set x 1\nset y 2");
        a.set_view(a.views.iter().position(|v| *v == "ir").unwrap());
        a.toggle();
        a.move_cursor(1);
        assert_eq!(a.tree.selected_path(a.roots.as_slice()), Some(vec![0, 0]));
        a.move_cursor(-1);
        a.toggle();
        a.move_cursor(1);
        assert_eq!(a.tree.selected_path(a.roots.as_slice()), Some(vec![0]));
    }

    #[test]
    fn cursor_clamps_to_visible_rows() {
        let mut a = app("set x 1");
        a.move_cursor(1000);
        assert!(a.tree.selected_path(a.roots.as_slice()).is_some());
        a.move_cursor(-1000);
        assert_eq!(a.tree.selected_path(a.roots.as_slice()), Some(vec![0]));
    }

    #[test]
    fn detail_reflects_cursor_node() {
        // In the IR view, expand the top-level node and move to a statement
        // child, whose detail table carries a "summary" row.
        let mut a = app("set x 1\nset y 2");
        a.toggle();
        a.move_cursor(1);
        let selected = a.tree.selected_path(a.roots.as_slice());
        let detail = a.current_detail(selected.as_deref());
        assert!(detail.iter().any(|(k, _)| k == "summary"));
    }
}
