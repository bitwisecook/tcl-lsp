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

//! Bounded HTTP transport for the embedded explorer applications.

use std::io::{self, Read as _, Write as _};
use std::net::TcpStream;
use std::time::{Duration, Instant};

const HEADER_LIMIT: usize = 8192;
const BODY_LIMIT: usize = 16384;
pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) fn read_head(
    stream: &mut TcpStream,
    deadline: Instant,
) -> io::Result<Option<(Vec<u8>, usize)>> {
    stream.set_write_timeout(Some(READ_TIMEOUT))?;
    let mut bytes = Vec::new();
    loop {
        if let Some(index) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            return Ok((index <= HEADER_LIMIT).then_some((bytes, index)));
        }
        if bytes.len() > HEADER_LIMIT || !read_more(stream, &mut bytes, deadline)? {
            return Ok(None);
        }
    }
}

pub(super) fn read_more(
    stream: &mut TcpStream,
    bytes: &mut Vec<u8>,
    deadline: Instant,
) -> io::Result<bool> {
    let time = deadline.saturating_duration_since(Instant::now());
    if time.is_zero() {
        return Ok(false);
    }
    stream.set_read_timeout(Some(time))?;
    let mut chunk = [0; 4096];
    let len = stream.read(&mut chunk)?;
    bytes.extend_from_slice(&chunk[..len]);
    Ok(len > 0)
}

pub(super) struct Headers<'a> {
    pub(super) method: &'a str,
    pub(super) path: &'a str,
    pub(super) host: Option<&'a str>,
    pub(super) origin: Option<&'a str>,
    pub(super) content_type: Option<&'a str>,
    pub(super) length: usize,
}

pub(super) fn parse_headers(bytes: &[u8]) -> Option<Headers<'_>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.split("\r\n");
    let mut request = lines.next()?.split_ascii_whitespace();
    let (method, path) = (request.next()?, request.next()?);
    if !matches!(request.next(), Some("HTTP/1.0" | "HTTP/1.1")) || request.next().is_some() {
        return None;
    }
    let (mut host, mut origin, mut content_type, mut length) = (None, None, None, None);
    for line in lines {
        let (key, value) = line.split_once(':')?;
        // registry-axis-ok: irreducible — HTTP Host header; until never
        let slot = if key.eq_ignore_ascii_case("host") {
            &mut host
        // registry-axis-ok: irreducible — HTTP Origin header; until never
        } else if key.eq_ignore_ascii_case("origin") {
            &mut origin
        } else if key.eq_ignore_ascii_case("content-type") {
            &mut content_type
        } else if key.eq_ignore_ascii_case("content-length") {
            &mut length
        } else if key.eq_ignore_ascii_case("transfer-encoding") {
            return None;
        } else {
            continue;
        };
        if slot.replace(value.trim()).is_some() {
            return None;
        }
    }
    let length = length.unwrap_or("0").parse().ok()?;
    (length <= BODY_LIMIT).then_some(Headers {
        method,
        path,
        host,
        origin,
        content_type,
        length,
    })
}

pub(super) fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    headers: &str,
    body: &[u8],
    head_only: bool,
) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
        Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n{headers}Connection: close\r\n\r\n",
        body.len()
    )?;
    if head_only {
        Ok(())
    } else {
        stream.write_all(body)
    }
}
