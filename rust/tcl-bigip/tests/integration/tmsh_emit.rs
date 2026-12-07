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

//! Public TMSH delta emission contracts.

use tcl_bigip::parser::parse_bigip_conf;
use tcl_bigip::tmsh_emit::emit_tmsh_delta;

#[test]
fn delta_keeps_pool_member_changes_and_reverse_include_order() {
    let old = r"
ltm pool /Common/keep {
    members {
        /Common/one:80 {
            address 192.0.2.1
        }
    }
}
ltm pool /Common/old_pool { }
ltm node /Common/old_node { }
";
    let new = r"
ltm pool /Common/new_pool { }
ltm pool /Common/keep {
    members {
        /Common/one:80 {
            address 192.0.2.1
        }
        /Common/two:80 {
            address 192.0.2.2
        }
    }
}
ltm node /Common/new_node { }
";
    let old_config = parse_bigip_conf(old, "Common");
    let new_config = parse_bigip_conf(new, "Common");
    let script = emit_tmsh_delta(
        &old_config,
        &new_config,
        old,
        new,
        &["pool", "unknown", "node", "pool"],
    );
    assert_eq!(
        script.text,
        concat!(
            "tmsh modify ltm pool /Common/keep members add { /Common/two:80 { address 192.0.2.2 } }\n",
            "tmsh delete ltm pool /Common/old_pool\n",
            "tmsh delete ltm node /Common/old_node\n",
            "tmsh delete ltm pool /Common/old_pool\n",
            "tmsh create ltm node /Common/new_node\n",
            "tmsh create ltm pool /Common/new_pool\n",
        ),
    );
    assert_eq!(script.command_count, 6);
}
