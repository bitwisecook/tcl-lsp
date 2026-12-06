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

use std::io::{self, Write as _};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::Path;
use std::time::Instant;

use serde_json::json;

use super::browse::{Catalog, Request};

const HTML: &str = include_str!("../../../gui/index-cache.html");
const CSS: &str = include_str!("../../../gui/index-cache.css");
const JS: &str = include_str!("../../../gui/index-cache.js");
const EXPLORER: &str = include_str!("../../../gui/explorer-core.js");
const EXPLORER_HTML: &str = include_str!("../../../gui/index.html");
use crate::commands::http::{self, READ_TIMEOUT};

pub(super) fn run(port: u16, database: Option<&Path>) -> anyhow::Result<u8> {
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))?;
    let host = listener.local_addr()?.to_string();
    println!("Index explorer serving at http://{host} (Ctrl-C to stop)");
    io::stdout().flush()?;
    let catalog = Catalog::new(database);
    for stream in listener.incoming() {
        let mut stream = stream?;
        let _ = serve(&mut stream, &host, &catalog);
    }
    Ok(0)
}

fn serve(stream: &mut TcpStream, host: &str, catalog: &Catalog) -> io::Result<()> {
    let deadline = Instant::now() + READ_TIMEOUT;
    let Some((mut bytes, headers_end)) = http::read_head(stream, deadline)? else {
        return invalid(stream);
    };
    let Some(headers) = http::parse_headers(&bytes[..headers_end]) else {
        return invalid(stream);
    };
    if headers.host != Some(host) {
        return response(stream, "403 Forbidden", "text/plain", b"Unexpected host");
    }
    if headers.method == "GET" && headers.length == 0 {
        return serve_asset(stream, headers.path);
    }
    if headers.method != "POST" || headers.path != "/api" {
        return response(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            b"Method not allowed",
        );
    }
    if headers.origin != Some(format!("http://{host}").as_str())
        || headers.content_type != Some("application/json")
    {
        return response(
            stream,
            "403 Forbidden",
            "text/plain",
            b"Expected a local browser request",
        );
    }
    let body_start = headers_end + 4;
    let end = body_start + headers.length;
    while bytes.len() < end {
        if !http::read_more(stream, &mut bytes, deadline)? {
            return invalid(stream);
        }
    }
    if bytes.len() != end {
        return invalid(stream);
    }
    let Ok(request) = serde_json::from_slice::<Request>(&bytes[body_start..end]) else {
        return invalid(stream);
    };
    let (status, data) = match catalog.execute(request) {
        Ok(data) => ("200 OK", data),
        Err(error) => (
            "422 Unprocessable Content",
            json!({"error": error.to_string()}),
        ),
    };
    response(
        stream,
        status,
        "application/json",
        data.to_string().as_bytes(),
    )
}

fn serve_asset(stream: &mut TcpStream, path: &str) -> io::Result<()> {
    let (content_type, body) = match path {
        // registry-axis-ok: irreducible — HTTP root route; until never
        "/" => ("text/html; charset=utf-8", HTML),
        "/index-cache.css" => ("text/css; charset=utf-8", CSS),
        "/index-cache.js" => ("text/javascript; charset=utf-8", JS),
        "/explorer-core.js" => ("text/javascript; charset=utf-8", EXPLORER),
        "/compiler.css" => (
            "text/css; charset=utf-8",
            EXPLORER_HTML
                .split_once("<style>")
                .and_then(|(_, css)| css.split_once("</style>"))
                .map_or("", |(css, _)| css),
        ),
        _ => return response(stream, "404 Not Found", "text/plain", b"Unknown asset"),
    };
    response(stream, "200 OK", content_type, body.as_bytes())
}

fn invalid(stream: &mut TcpStream) -> io::Result<()> {
    response(stream, "400 Bad Request", "text/plain", b"Invalid request")
}

fn response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> io::Result<()> {
    const HEADERS: &str = concat!(
        "Referrer-Policy: no-referrer\r\n",
        "Cross-Origin-Resource-Policy: same-origin\r\n",
        "Content-Security-Policy: default-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'\r\n",
    );
    http::respond(stream, status, content_type, HEADERS, body, false)
}
