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

//! Whole-document and range formatting requests.

use std::future::Future;
use std::sync::Arc;

use ls_types::{
    DocumentFormattingParams, DocumentRangeFormattingParams, FormattingOptions, TextEdit, Uri,
};
use tcl_ide_format::formatting::{
    FormatterConfig, formatting_with_analysis, range_formatting_with_analysis,
};
use tcl_ide_model::positions::LspRange;
use tcl_lsp_session::document_requests::{DocumentRequestHost, LocalDocumentSource};
use tcl_lsp_session::positions::lift_lsp_range;
use tcl_lsp_session::rt;
use tcl_lsp_session::serve_error::{ServeError, ServeErrorCode, ServeResult};

/// The analysis input and original editor text from one admitted snapshot.
pub struct FormattingSource {
    pub document: LocalDocumentSource,
    /// Original terminators govern automatic line endings and edit ranges.
    pub raw_text: Arc<str>,
}

/// Source admission and per-document settings for formatting requests.
pub trait FormattingHost: DocumentRequestHost {
    /// Read the current document once its database revision is ready.
    fn read_formatting_source(
        &self,
        uri: &Uri,
    ) -> impl Future<Output = ServeResult<Option<FormattingSource>>> + Send;

    /// Resolve live settings for the captured dialect and apply request indentation.
    fn resolve_formatter_config(
        &self,
        uri: &Uri,
        dialect: &str,
        options: &FormattingOptions,
    ) -> impl Future<Output = FormatterConfig> + Send;
}

/// Return formatting edits for the whole document.
pub async fn format_document(
    host: &impl FormattingHost,
    params: DocumentFormattingParams,
) -> ServeResult<Option<Vec<TextEdit>>> {
    format_source(host, &params.text_document.uri, &params.options, None).await
}

/// Return formatting edits for the requested selection.
pub async fn format_range(
    host: &impl FormattingHost,
    params: DocumentRangeFormattingParams,
) -> ServeResult<Option<Vec<TextEdit>>> {
    let range = LspRange {
        start_line: params.range.start.line,
        start_character: params.range.start.character,
        end_line: params.range.end.line,
        end_character: params.range.end.character,
    };
    format_source(
        host,
        &params.text_document.uri,
        &params.options,
        Some(range),
    )
    .await
}

async fn format_source(
    host: &impl FormattingHost,
    uri: &Uri,
    options: &FormattingOptions,
    range: Option<LspRange>,
) -> ServeResult<Option<Vec<TextEdit>>> {
    let Some(FormattingSource { document, raw_text }) = host.read_formatting_source(uri).await?
    else {
        return Ok(None);
    };
    let analysis = host.analysis_for(uri, &document).await?;
    let config = host
        .resolve_formatter_config(uri, &document.dialect, options)
        .await;
    let (request, worker) = match range {
        Some(range) => (
            "range_formatting",
            rt::spawn_blocking(move || {
                range_formatting_with_analysis(&raw_text, range, &config, &analysis)
            }),
        ),
        None => (
            "formatting",
            rt::spawn_blocking(move || formatting_with_analysis(&raw_text, &config, &analysis)),
        ),
    };
    let edits = worker.await.map_err(|err| ServeError {
        code: ServeErrorCode::InternalError,
        message: format!("{request} worker panicked: {err}").into(),
        data: None,
    })?;
    if edits.is_empty() {
        return Ok(None);
    }
    Ok(Some(
        edits
            .into_iter()
            .map(|edit| TextEdit {
                range: lift_lsp_range(edit.range),
                new_text: edit.new_text,
            })
            .collect(),
    ))
}
