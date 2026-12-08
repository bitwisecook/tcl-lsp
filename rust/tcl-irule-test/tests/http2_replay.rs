// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify it under
// the terms of the GNU Affero General Public License as published by the Free
// Software Foundation, either version 3 of the License, or (at your option) any
// later version.
//
// This program is distributed in the hope that it will be useful, but WITHOUT
// ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
// FOR A PARTICULAR PURPOSE. See the GNU Affero General Public License for more
// details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program. If not, see <https://www.gnu.org/licenses/>.
// SPDX-License-Identifier: AGPL-3.0-or-later

use tcl_irule_test::LiveSession;

#[test]
fn http2_stream_frames_follow_the_measured_backend_protocol() {
    let mut session = LiveSession::embedded().expect("start the simulator");
    assert_eq!(
        session
            .eval(include_str!("fixtures/http2_replay.tcl"))
            .expect("replay the interleaved HTTP/2 fixture"),
        "STATE-3 replay OK"
    );
}
