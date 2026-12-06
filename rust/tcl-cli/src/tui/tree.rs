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

use std::collections::HashSet;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, List, ListState};

pub(crate) trait TreeModel {
    fn child_count(&self, path: &[usize]) -> usize;
    fn label(&self, path: &[usize]) -> String;
}

#[derive(Default)]
pub(crate) struct Tree {
    expanded: HashSet<Vec<usize>>,
    list: ListState,
}

struct Row {
    path: Vec<usize>,
    expanded: bool,
    children: usize,
}

impl Tree {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    fn rows(&self, model: &(impl TreeModel + ?Sized)) -> Vec<Row> {
        let mut rows = Vec::new();
        self.walk(model, &mut Vec::new(), model.child_count(&[]), &mut rows);
        rows
    }

    fn walk(
        &self,
        model: &(impl TreeModel + ?Sized),
        path: &mut Vec<usize>,
        children: usize,
        rows: &mut Vec<Row>,
    ) {
        for index in 0..children {
            path.push(index);
            let children = model.child_count(path);
            let expanded = children > 0 && self.expanded.contains(path);
            rows.push(Row {
                path: path.clone(),
                expanded,
                children,
            });
            if expanded {
                self.walk(model, path, children, rows);
            }
            path.pop();
        }
    }

    fn selected(&self) -> usize {
        self.list.selected().unwrap_or_default()
    }

    pub(crate) fn selected_path(&self, model: &(impl TreeModel + ?Sized)) -> Option<Vec<usize>> {
        self.rows(model)
            .into_iter()
            .nth(self.selected())
            .map(|r| r.path)
    }

    pub(crate) fn reveal(&mut self, model: &impl TreeModel, path: &[usize]) {
        self.expanded
            .extend((1..path.len()).map(|len| path[..len].to_vec()));
        self.list
            .select(self.rows(model).iter().position(|row| row.path == path));
    }

    pub(crate) fn move_cursor(&mut self, model: &(impl TreeModel + ?Sized), delta: isize) {
        let count = self.rows(model).len();
        let next = self.selected().saturating_add_signed(delta);
        self.list.select((count > 0).then(|| next.min(count - 1)));
    }

    pub(crate) fn toggle(&mut self, model: &(impl TreeModel + ?Sized)) {
        let Some(row) = self.rows(model).into_iter().nth(self.selected()) else {
            return;
        };
        if row.children > 0 && !self.expanded.remove(&row.path) {
            self.expanded.insert(row.path);
        }
    }

    pub(crate) fn open(&mut self, model: &(impl TreeModel + ?Sized)) {
        let cursor = self.selected();
        if let Some(row) = self.rows(model).into_iter().nth(cursor)
            && row.children > 0
        {
            if row.expanded {
                self.list.select(Some(cursor + 1));
            } else {
                self.expanded.insert(row.path);
            }
        }
    }

    pub(crate) fn close(&mut self, model: &(impl TreeModel + ?Sized)) {
        let rows = self.rows(model);
        let Some(row) = rows.get(self.selected()) else {
            return;
        };
        if !self.expanded.remove(&row.path) && row.path.len() > 1 {
            let parent = &row.path[..row.path.len() - 1];
            self.list
                .select(rows.iter().position(|row| row.path == parent));
        }
    }

    pub(crate) fn draw(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        model: &(impl TreeModel + ?Sized),
        title: &str,
        style: Style,
    ) -> Option<Vec<usize>> {
        let rows = self.rows(model);
        let selected = (!rows.is_empty()).then(|| self.selected().min(rows.len() - 1));
        self.list.select(selected);
        let items = rows.iter().map(|row| {
            let indent = "  ".repeat(row.path.len() - 1);
            let marker = match (row.children > 0, row.expanded) {
                (true, true) => "▼ ",
                (true, false) => "▶ ",
                (false, _) => "  ",
            };
            format!("{indent}{marker}{}", model.label(&row.path))
        });
        frame.render_stateful_widget(
            List::new(items)
                .block(Block::bordered().title(title))
                .highlight_style(style.add_modifier(Modifier::REVERSED)),
            area,
            &mut self.list,
        );
        selected.map(|index| rows[index].path.clone())
    }
}

impl TreeModel for [tcl_explorer::ViewNode] {
    fn child_count(&self, path: &[usize]) -> usize {
        if path.is_empty() {
            self.len()
        } else {
            view_node_at(self, path).map_or(0, |node| node.children.len())
        }
    }

    fn label(&self, path: &[usize]) -> String {
        view_node_at(self, path).map_or_else(String::new, |node| node.label.clone())
    }
}

pub(crate) fn view_node_at<'a>(
    mut roots: &'a [tcl_explorer::ViewNode],
    path: &[usize],
) -> Option<&'a tcl_explorer::ViewNode> {
    let (&last, parents) = path.split_last()?;
    for &index in parents {
        roots = &roots.get(index)?.children;
    }
    roots.get(last)
}
