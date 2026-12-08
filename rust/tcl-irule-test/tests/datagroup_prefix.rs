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

use tcl_irule_test::LiveSession;

#[test]
fn s6_internal_string_data_groups_preserve_prefix_direction_and_record_order() {
    let mut session = LiveSession::embedded().expect("start the iRules simulator");
    session
        .eval("::orch::init -tmos_version 21.1.0.1; ::orch::configure -profiles {HTTP TCP}")
        .expect("configure the measured release and profile stack");
    session
        .add_datagroup("short_first", "string", "/probe/ short /probe/detail/ long")
        .expect("register the short-first data group");
    session
        .add_datagroup("long_first", "string", "/probe/detail/ long /probe/ short")
        .expect("register the long-first data group");
    session
        .load_irule(
            r"when HTTP_REQUEST priority 500 {
    set item [HTTP::path]
    set ::observed {}
    foreach group {short_first long_first} {
        lappend ::observed [list \
            [class match -value $item starts_with $group] \
            [class search -value $group starts_with $item] \
            [class get $group]]
    }
}",
        )
        .expect("load the S6 observations");

    for (request, expected) in [
        (
            "/probe/detail/item",
            "{long {} {{/probe/ short} {/probe/detail/ long}}} {long {} {{/probe/detail/ long} {/probe/ short}}}",
        ),
        (
            "/probe/",
            "{short short {{/probe/ short} {/probe/detail/ long}}} {short long {{/probe/detail/ long} {/probe/ short}}}",
        ),
        (
            "/control",
            "{{} {} {{/probe/ short} {/probe/detail/ long}}} {{} {} {{/probe/detail/ long} {/probe/ short}}}",
        ),
    ] {
        session
            .run_http_request(&format!("-uri {request}"))
            .expect("run an S6 request");
        assert_eq!(
            session
                .eval("set ::observed")
                .expect("read the recorded values"),
            expected,
            "{request}",
        );
    }

    session
        .eval("set ::tmm::tmos_version 21.1.0.0")
        .expect("switch to an unmeasured release");
    let result = session
        .eval("list [catch {class search -value short_first starts_with /probe/}] [catch {class get short_first}]")
        .expect("probe the unmeasured command forms");
    assert_eq!(result, "1 1");
}
