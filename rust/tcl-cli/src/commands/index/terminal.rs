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

use std::collections::BTreeMap;
use std::path::Path;

use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::termina::Event;
use ratatui::termina::event::{KeyCode, KeyEvent, KeyEventKind, Modifiers};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders, Gauge, List, ListState, Paragraph, Wrap};
use serde_json::Value;

use tcl_lsp_core::workspace_index::persistence::inspection::{Table, fuzzy_match};

use crate::tui::tree::Tree;

use super::browse::{Catalog, Request};

mod details;
use details::Details;

const COMMANDS: &[&str] = &[
    "All databases",
    "Files",
    "Contexts",
    "Artifacts",
    "Database details",
    "Saved context",
    "Validate source",
    "Drop record",
    "Refresh",
    "Quit",
];

#[derive(Default, Eq, PartialEq)]
enum Mode {
    #[default]
    Browse,
    Search,
    Palette,
    Links,
    Confirm,
}

struct Browser {
    catalog: Catalog,
    databases: Vec<Value>,
    database: Option<String>,
    epoch: u64,
    table: Table,
    record_key: Option<String>,
    record: Value,
    page: Vec<String>,
    labels: BTreeMap<String, String>,
    next: Option<String>,
    query: String,
    command_query: String,
    cursor: usize,
    detail: Tree,
    detail_focused: bool,
    detail_scroll: u16,
    assembly: Option<usize>,
    mode: Mode,
    status: String,
}

impl Browser {
    fn new(database: Option<&Path>) -> Self {
        Self {
            catalog: Catalog::new(database),
            databases: Vec::new(),
            database: None,
            epoch: 0,
            table: Table::Files,
            record_key: None,
            record: Value::Null,
            page: Vec::new(),
            labels: BTreeMap::new(),
            next: None,
            query: String::new(),
            command_query: String::new(),
            cursor: 0,
            detail: Tree::default(),
            detail_focused: false,
            detail_scroll: 0,
            assembly: None,
            mode: Mode::Browse,
            status: String::new(),
        }
    }

    fn home(&mut self) -> anyhow::Result<()> {
        self.databases = self
            .catalog
            .execute(Request::Databases)?
            .as_array()
            .cloned()
            .unwrap_or_default();
        self.database = None;
        self.query.clear();
        self.record_key = None;
        self.cursor = 0;
        self.record = Value::Null;
        self.assembly = None;
        self.detail_focused = false;
        self.reset_detail();
        self.status = format!("{} saved databases", self.databases.len());
        Ok(())
    }

    fn visible_databases(&self) -> impl Iterator<Item = &Value> {
        self.databases.iter().filter(|row| {
            let label = format!("{} {}", row["label"], row["producer"]["source"]);
            fuzzy_match(&label, &self.query)
        })
    }

    fn commands(&self) -> impl Iterator<Item = (usize, &'static str)> + '_ {
        COMMANDS
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, label)| fuzzy_match(label, &self.command_query))
    }

    fn labels(&self) -> Vec<String> {
        if self.mode == Mode::Palette {
            return self.commands().map(|(_, label)| label.to_owned()).collect();
        }
        if self.mode == Mode::Links {
            return self.record["links"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|link| link["label"].as_str().map(str::to_owned))
                .collect();
        }
        if self.database.is_none() {
            return self
                .visible_databases()
                .map(|row| {
                    let label = row["label"].as_str().unwrap_or_default();
                    if let Some(error) = row["error"].as_str() {
                        format!("{label} · {error}")
                    } else {
                        format!(
                            "{label} · {} files · {} artifacts",
                            row["files"], row["artifacts"]
                        )
                    }
                })
                .collect();
        }
        if let Some(function) = self.assembly {
            return self.record["disassembly"][function]["instructions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| {
                    if let Some(label) = row["label"].as_str() {
                        format!("{label}:")
                    } else {
                        format!(
                            "{}  {}",
                            row["offset"],
                            row["fullText"].as_str().unwrap_or_default()
                        )
                    }
                })
                .collect();
        }
        self.page
            .iter()
            .map(|key| {
                self.labels
                    .get(key)
                    .map_or_else(|| key.clone(), |label| format!("{label} · {key}"))
            })
            .chain(self.next.as_ref().map(|_| "More records…".to_owned()))
            .collect()
    }

    fn load_page(&mut self, append: bool) -> anyhow::Result<()> {
        let Some(id) = self.database.clone() else {
            return Ok(());
        };
        let page = self.catalog.execute(Request::List {
            id,
            table: self.table,
            after: if append { self.next.clone() } else { None },
            query: self.query.clone(),
        })?;
        if !append {
            self.page.clear();
            self.labels.clear();
            self.cursor = 0;
        }
        self.page.extend(
            page["keys"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|key| key.as_str().map(str::to_owned)),
        );
        if let Some(labels) = page["labels"].as_object() {
            self.labels.extend(
                labels
                    .iter()
                    .filter_map(|(key, label)| Some((key.clone(), label.as_str()?.to_owned()))),
            );
        }
        self.next = page["next"].as_str().map(str::to_owned);
        Ok(())
    }

    fn database_details(&mut self) -> anyhow::Result<()> {
        if let Some(id) = self.database.clone() {
            self.record = self.catalog.execute(Request::Database { id })?;
            self.epoch = self.record["dropEpoch"].as_u64().unwrap_or_default();
            self.record_key = None;
            self.assembly = None;
            self.detail_focused = false;
            self.reset_detail();
        }
        Ok(())
    }

    fn table(&mut self, table: Table) -> anyhow::Result<()> {
        self.table = table;
        self.query.clear();
        self.database_details()?;
        self.load_page(false)
    }

    fn select(&mut self) -> anyhow::Result<()> {
        if self.database.is_none() {
            let selected = self.visible_databases().nth(self.cursor).cloned();
            if let Some(row) = selected {
                let table =
                    if row["files"] == 0 && row["artifacts"].as_u64().unwrap_or_default() > 0 {
                        Table::Artifacts
                    } else {
                        Table::Files
                    };
                self.database = row["id"].as_str().map(str::to_owned);
                self.table(table)?;
            }
        } else if let Some(function) = self.assembly {
            let target = &self.record["disassembly"][function]["instructions"][self.cursor]["jumpTarget"]
                ["targetIdx"];
            if let Some(target) = target
                .as_u64()
                .and_then(|target| usize::try_from(target).ok())
            {
                self.cursor = target;
                self.reset_detail();
            }
        } else if let Some(key) = self.page.get(self.cursor).cloned() {
            self.select_record(key)?;
        } else if self.next.is_some() {
            self.load_page(true)?;
        }
        Ok(())
    }

    fn select_record(&mut self, key: String) -> anyhow::Result<()> {
        if let Some(id) = self.database.clone() {
            self.record = self.catalog.execute(Request::Record {
                id,
                table: self.table,
                key: key.clone(),
            })?;
            self.record_key = Some(key);
            self.reset_detail();
        }
        Ok(())
    }

    fn saved_context(&mut self) -> anyhow::Result<()> {
        if let Some(context) = self.record["context"].as_str().map(str::to_owned) {
            self.table(Table::Contexts)?;
            self.select_record(context)?;
        }
        Ok(())
    }

    fn validate(&mut self) -> anyhow::Result<()> {
        if let (Some(id), Some(key)) = (self.database.clone(), self.record_key.clone()) {
            self.record["validation"] = self.catalog.execute(Request::Validate {
                id,
                table: self.table,
                key,
            })?;
            let status = match self.record["validation"]["matched"].as_bool() {
                Some(true) => "Source matches saved inputs",
                Some(false) => "Source differs from saved inputs",
                None => "Integrity check complete",
            };
            status.clone_into(&mut self.status);
            self.reset_detail();
            if self.assembly.is_none() {
                self.detail
                    .open(&Details::new(&self.record, None, self.cursor));
            }
        }
        Ok(())
    }

    fn drop_record(&mut self) -> anyhow::Result<()> {
        if let (Some(id), Some(key), Some(revision)) = (
            self.database.clone(),
            self.record_key.clone(),
            self.record["revision"].as_str(),
        ) {
            self.catalog.execute(Request::Drop {
                id,
                table: self.table,
                key,
                epoch: self.epoch,
                revision: revision.to_owned(),
            })?;
            self.database_details()?;
            self.load_page(false)?;
            "Dropped saved record".clone_into(&mut self.status);
        }
        Ok(())
    }

    fn assembly(&mut self, advance: bool) {
        let len = self.record["disassembly"].as_array().map_or(0, Vec::len);
        if len > 0 {
            self.assembly = Some(
                self.assembly
                    .filter(|_| advance)
                    .map_or(0, |index| (index + 1) % len),
            );
            self.cursor = 0;
            self.reset_detail();
        }
    }

    fn reset_detail(&mut self) {
        self.detail_scroll = 0;
        self.detail.reset();
        if self.assembly.is_some() {
            self.detail
                .open(&Details::new(&self.record, self.assembly, self.cursor));
        }
    }

    fn command(&mut self, index: usize) -> anyhow::Result<bool> {
        match index {
            1 => self.table(Table::Files)?,
            2 => self.table(Table::Contexts)?,
            3 => self.table(Table::Artifacts)?,
            4 => self.database_details()?,
            5 => self.saved_context()?,
            6 => self.validate()?,
            7 if self.record["revision"].is_string() => self.mode = Mode::Confirm,
            8 if self.database.is_some() => {
                self.database_details()?;
                self.load_page(false)?;
            }
            0 | 8 => self.home()?,
            9 => return Ok(false),
            _ => {}
        }
        Ok(true)
    }

    fn key(&mut self, key: KeyEvent) -> anyhow::Result<bool> {
        if self.mode == Mode::Confirm {
            self.mode = Mode::Browse;
            if matches!(key.code, KeyCode::Char('y' | 'Y')) {
                self.drop_record()?;
            }
            return Ok(true);
        }
        if self.mode == Mode::Browse && self.detail_focused && self.tree_key(key.code) {
            return Ok(true);
        }
        if matches!(key.code, KeyCode::Up | KeyCode::Down) {
            self.cursor = if key.code == KeyCode::Up {
                self.cursor.saturating_sub(1)
            } else {
                (self.cursor + 1).min(self.labels().len().saturating_sub(1))
            };
            if self.mode == Mode::Browse && self.assembly.is_some() {
                self.reset_detail();
            }
            return Ok(true);
        }
        let palette = matches!(key.code, KeyCode::Char('p' | 'P'))
            && key.modifiers.contains(Modifiers::SHIFT)
            && key
                .modifiers
                .intersects(Modifiers::SUPER | Modifiers::CONTROL | Modifiers::META);
        if palette || key.code == KeyCode::Function(2) {
            self.mode = Mode::Palette;
            self.detail_focused = false;
            self.command_query.clear();
            self.cursor = 0;
            if self.assembly.is_some() {
                self.reset_detail();
            }
            return Ok(true);
        }
        match self.mode {
            Mode::Search | Mode::Palette => self.search_key(key.code),
            Mode::Browse => self.browse_key(key.code),
            Mode::Links => self.link_key(key.code),
            Mode::Confirm => unreachable!(),
        }
    }

    fn search_key(&mut self, key: KeyCode) -> anyhow::Result<bool> {
        let palette = self.mode == Mode::Palette;
        let query = if palette {
            &mut self.command_query
        } else {
            &mut self.query
        };
        match key {
            KeyCode::Char(ch) if !ch.is_control() && query.len() < 512 => query.push(ch),
            KeyCode::Backspace => {
                query.pop();
            }
            KeyCode::Enter => {
                self.mode = Mode::Browse;
                if palette {
                    let selected = self.commands().nth(self.cursor);
                    if let Some((index, _)) = selected {
                        return self.command(index);
                    }
                } else {
                    self.select()?;
                }
                return Ok(true);
            }
            KeyCode::Escape => {
                self.mode = Mode::Browse;
                return Ok(true);
            }
            _ => return Ok(true),
        }
        self.cursor = 0;
        if !palette {
            self.load_page(false)?;
        }
        Ok(true)
    }

    fn link_key(&mut self, key: KeyCode) -> anyhow::Result<bool> {
        if key == KeyCode::Escape {
            self.mode = Mode::Browse;
        } else if key == KeyCode::Enter {
            let link = &self.record["links"][self.cursor];
            if let Some(target) = link["key"].as_str().map(str::to_owned) {
                let table = if link["table"] == "artifacts" {
                    Table::Artifacts
                } else {
                    Table::Files
                };
                self.mode = Mode::Browse;
                self.table(table)?;
                self.select_record(target)?;
            }
        }
        Ok(true)
    }

    fn tree_key(&mut self, key: KeyCode) -> bool {
        let model = Details::new(&self.record, self.assembly, self.cursor);
        match key {
            KeyCode::Up => self.detail.move_cursor(&model, -1),
            KeyCode::Down => self.detail.move_cursor(&model, 1),
            KeyCode::Right => self.detail.open(&model),
            KeyCode::Left => self.detail.close(&model),
            KeyCode::Enter | KeyCode::Char(' ') => self.detail.toggle(&model),
            KeyCode::Escape | KeyCode::Char('t') | KeyCode::BackTab => self.detail_focused = false,
            _ => return false,
        }
        self.detail_scroll = 0;
        true
    }

    fn browse_key(&mut self, key: KeyCode) -> anyhow::Result<bool> {
        match key {
            KeyCode::Char('q') => return Ok(false),
            KeyCode::Escape | KeyCode::Left if self.assembly.take().is_some() => {
                self.cursor = 0;
                self.reset_detail();
            }
            KeyCode::Escape | KeyCode::Left if self.record_key.is_some() => {
                self.database_details()?;
            }
            KeyCode::Escape | KeyCode::Left => self.home()?,
            KeyCode::Enter | KeyCode::Right => self.select()?,
            KeyCode::Char('t') | KeyCode::BackTab if self.record.get("eviction").is_some() => {
                self.detail_focused = true;
            }
            KeyCode::Char('/') => {
                self.mode = Mode::Search;
                self.detail_focused = false;
                self.assembly = None;
                self.reset_detail();
            }
            KeyCode::Char('l')
                if self.record["links"]
                    .as_array()
                    .is_some_and(|links| !links.is_empty()) =>
            {
                self.mode = Mode::Links;
                self.detail_focused = false;
                self.cursor = 0;
            }
            KeyCode::Char('v') => self.validate()?,
            KeyCode::Char('d') if self.record["revision"].is_string() => self.mode = Mode::Confirm,
            KeyCode::Char('c') => self.saved_context()?,
            KeyCode::Char('a') => self.assembly(true),
            KeyCode::Tab if self.database.is_some() => self.table(match self.table {
                Table::Files => Table::Contexts,
                Table::Contexts => Table::Artifacts,
                Table::Artifacts => Table::Files,
            })?,
            KeyCode::PageUp => self.detail_scroll = self.detail_scroll.saturating_sub(12),
            KeyCode::PageDown => self.detail_scroll = self.detail_scroll.saturating_add(12),
            _ => {}
        }
        Ok(true)
    }
}

pub(super) fn run(database: Option<&Path>) -> anyhow::Result<u8> {
    let mut browser = Browser::new(database);
    browser.home()?;
    let (mut terminal, events) = crate::tui::init_terminal()?;
    let result = (|| {
        loop {
            terminal.draw(|frame| draw(frame, &mut browser))?;
            if let Event::Key(key) = events.read(|event| {
                matches!(event, Event::Key(key) if key.kind == KeyEventKind::Press)
                    || matches!(event, Event::WindowResized(_))
            })? {
                match browser.key(key) {
                    Ok(false) => return Ok(()),
                    Ok(true) => {}
                    Err(error) => browser.status = error.to_string(),
                }
            }
        }
    })();
    let restored = crate::tui::restore_terminal(&mut terminal);
    result.and(restored)?;
    Ok(0)
}

fn clean(text: &str) -> String {
    text.chars()
        .flat_map(|ch| {
            if ch.is_control() && ch != '\n' && ch != '\t' {
                ch.escape_default().collect::<Vec<_>>()
            } else {
                vec![ch]
            }
        })
        .collect()
}

fn draw(frame: &mut ratatui::Frame, browser: &mut Browser) {
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(2)])
        .split(frame.area());
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(36), Constraint::Percentage(64)])
        .split(outer[0]);
    let list_title = match browser.mode {
        Mode::Palette => format!(" Commands /{} ", browser.command_query),
        Mode::Search => format!(" Search /{} ", browser.query),
        Mode::Links => " Related records ".to_owned(),
        _ if browser.assembly.is_some() => " Instructions · Enter follows a jump ".to_owned(),
        _ if browser.database.is_none() => " Databases ".to_owned(),
        _ => format!(" {:?} ", browser.table),
    };
    let labels = browser.labels();
    let mut state =
        ListState::default().with_selected((!labels.is_empty()).then_some(browser.cursor));
    frame.render_stateful_widget(
        List::new(labels.iter().map(|item| clean(item)))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(clean(&list_title)),
            )
            .highlight_style(
                Style::new()
                    .fg(if browser.detail_focused {
                        Color::Gray
                    } else {
                        Color::Cyan
                    })
                    .add_modifier(Modifier::REVERSED),
            ),
        columns[0],
        &mut state,
    );
    draw_detail(frame, browser, columns[1]);
    let keys = if browser.mode == Mode::Confirm {
        "Drop selected saved record?  y confirm · any other key cancels"
    } else if browser.detail_focused {
        "↑↓ Move · ←→ Collapse/expand · Enter Toggle · PgUp/PgDn Scroll value · Esc Back"
    } else {
        "/ Search · F2 Commands · Tab Tables · t Tree · a Bytecode · c Context · l Links · v Validate · d Drop · q Quit"
    };
    frame.render_widget(
        Paragraph::new(Text::from(vec![
            Line::from(keys).style(Style::new().fg(Color::Cyan)),
            Line::from(clean(&browser.status)),
        ])),
        outer[1],
    );
}

fn draw_detail(frame: &mut ratatui::Frame, browser: &mut Browser, area: ratatui::layout::Rect) {
    let Some(eviction) = browser.record.get("eviction") else {
        frame.render_widget(
            Paragraph::new("Select a saved index to see its source, build and retention score.")
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(" Tcl Index Explorer "),
                ),
            area,
        );
        return;
    };
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(area);
    let inherited = eviction.get("database").unwrap_or(eviction);
    let units = inherited["decayedUseUnits"].as_u64().unwrap_or_default();
    let per_use = inherited["unitsPerUse"].as_u64().unwrap_or(1).max(1);
    let percent =
        u16::try_from((units.saturating_mul(100) / (64 * per_use)).min(100)).unwrap_or(100);
    let label = if eviction["policy"] == "shared" {
        format!("Shared artifact · database score {}", inherited["score"])
    } else if eviction["policy"] == "artifact" {
        format!(
            "Write {} / {} · database score {}",
            eviction["writeOrder"], eviction["latestWrite"], inherited["score"]
        )
    } else {
        format!(
            "Score {} · {} ms · {} KiB",
            inherited["score"], inherited["rebuildMs"], inherited["sizeKib"]
        )
    };
    frame.render_widget(
        Gauge::default()
            .block(Block::bordered().title(" Eviction "))
            .gauge_style(Style::new().fg(Color::Cyan))
            .percent(percent)
            .label(label),
        rows[0],
    );
    let model = Details::new(&browser.record, browser.assembly, browser.cursor);
    let selected = browser.detail.selected_path(&model);
    let title = if let Some(function) = browser.assembly {
        let name = browser.record["disassembly"][function]["name"]
            .as_str()
            .unwrap_or_default();
        format!(" {} · a next function ", clean(name))
    } else {
        " Saved contents · t to focus ".to_owned()
    };
    let colour = if browser.detail_focused {
        Color::Cyan
    } else {
        Color::Gray
    };
    let mut tree_area = rows[1];
    if let Some((name, value)) = model.preview(selected.as_deref()) {
        let panes = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Fill(2), Constraint::Fill(1)])
            .split(rows[1]);
        tree_area = panes[0];
        frame.render_widget(
            Paragraph::new(clean(&value))
                .wrap(Wrap { trim: false })
                .scroll((browser.detail_scroll, 0))
                .block(Block::bordered().title(format!(" {} ", clean(&name)))),
            panes[1],
        );
    }
    browser
        .detail
        .draw(frame, tree_area, &model, &title, Style::new().fg(colour));
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;

    #[test]
    fn tree_focus_expands_saved_fields_and_returns_to_the_list() {
        let mut browser = Browser::new(None);
        browser.record = json!({
            "facts": {"procedures": 1},
            "eviction": {"score": 1024},
        });
        browser.cursor = 3;
        browser.browse_key(KeyCode::Char('t')).unwrap();
        assert!(browser.detail_focused);
        assert!(browser.tree_key(KeyCode::Right));
        assert!(browser.tree_key(KeyCode::Down));
        assert_eq!(browser.cursor, 3);

        let mut terminal = Terminal::new(TestBackend::new(100, 25)).unwrap();
        terminal.draw(|frame| draw(frame, &mut browser)).unwrap();
        let output: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(output.contains("▼ facts"));
        assert!(output.contains("procedures · 1"));

        assert!(browser.tree_key(KeyCode::Left));
        assert!(browser.tree_key(KeyCode::Left));
        assert!(browser.tree_key(KeyCode::Escape));
        assert!(!browser.detail_focused);
        assert_eq!(browser.cursor, 3);
    }
}
