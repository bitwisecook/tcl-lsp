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

//! The selection's text, moved into the body of the new procedure.

use tcl_compiler::segmenter::SegmentedCommand;
use tcl_registry::{ArgRole, CommandRegistry};

use super::super::{FrameWalk, token_end_offset};

/// The words of the selection whose line breaks are part of a value.
pub(super) struct ValueWords<'a> {
    pub(super) source: &'a str,
    pub(super) registry: &'a CommandRegistry,
    pub(super) walk: &'a FrameWalk,
    pub(super) spans: Vec<(u32, u32)>,
}

impl ValueWords<'_> {
    /// Collect the words of `command` that hold a line break and are no script.
    pub(super) fn collect(&mut self, command: &SegmentedCommand, depth: u32) {
        let mut scripts = self.walk.same_frame_regions(self.source, command);
        scripts.extend(self.walk.frame_shifted_regions(self.source, command));
        // Brackets inside a word are part of that word.
        scripts.retain(|(start, _)| {
            let Some(opener) = start.checked_sub(1) else {
                return false;
            };
            self.source.as_bytes().get(opener) == Some(&b'{')
                || command
                    .argv
                    .iter()
                    .any(|token| token.span.start() as usize == opener)
        });
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let expressions = self
            .registry
            .arg_indices_for_role(command.name(), &args, ArgRole::Expr);
        for (index, token) in command.argv.iter().enumerate() {
            let start = token.span.start();
            // A word of several parts reaches to the next word.
            let end = command.argv.get(index + 1).map_or_else(
                || super::super::command_span_offsets(self.source, command).1,
                |next| next.span.start(),
            );
            let end = end.max(token_end_offset(self.source, *token));
            let holds_script = !expressions.contains(&index.wrapping_sub(1))
                && scripts
                    .iter()
                    .any(|(from, to)| *from > start as usize && *to <= end as usize);
            let quoted = matches!(
                self.source.as_bytes().get(start as usize),
                Some(b'{' | b'"' | b'[')
            );
            if quoted && !holds_script {
                let word_end = if self.source.as_bytes().get(start as usize) == Some(&b'"') {
                    end
                } else {
                    token_end_offset(self.source, *token)
                };
                self.spans.push((start, word_end));
            }
        }
        if crate::references::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            return;
        }
        for (start, end) in scripts {
            let (Some(text), Ok(from)) = (self.source.get(start..end), u32::try_from(start)) else {
                continue;
            };
            for inner in self.walk.segment(text, from) {
                self.collect(&inner, depth + 1);
            }
        }
    }

    /// The selection's lines at the indentation of a procedure body. A line
    /// that starts inside a value stays as it is.
    pub(super) fn indented(&self, block: (u32, u32), block_indent: &str) -> String {
        let text = self
            .source
            .get(block.0 as usize..block.1 as usize)
            .unwrap_or("");
        let mut out = String::new();
        let mut at = block.0 as usize;
        for line in text.split_inclusive('\n') {
            let inside = self
                .spans
                .iter()
                .any(|(start, end)| (*start as usize) < at && at < *end as usize);
            if inside {
                out.push_str(line);
            } else {
                let stripped = line.strip_prefix(block_indent).unwrap_or(line);
                if !stripped.trim().is_empty() {
                    out.push_str("    ");
                    out.push_str(stripped);
                } else if line.ends_with('\n') {
                    out.push('\n');
                }
            }
            at += line.len();
        }
        out.push('\n');
        out
    }
}
