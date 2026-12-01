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

//! `cmd_binary::native_ensemble_tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_runtime_api::Code;

fn values(words: &[&str]) -> Vec<Value> {
    words.iter().map(|word| Value::string(*word)).collect()
}

#[test]
fn binary_bootstrap_retains_real_nested_tokens_and_configuration() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let mut vm = crate::fixture::core(
            tcl_registry::model::ingress::resolve_environment(dialect).unit_profile(),
        );
        for (head, args) in [
            ("binary", vec!["encode", "hex", "ABC"]),
            ("::tcl::binary::encode", vec!["hex", "ABC"]),
            ("::tcl::binary::encode::hex", vec!["ABC"]),
        ] {
            let result = vm.try_invoke_command(head, &values(&args)).unwrap();
            assert_eq!(result.code, Code::Ok, "{dialect}: {head}");
            assert_eq!(&*result.result.to_str(), "414243", "{dialect}: {head}");
        }
        let abbreviated = vm
            .try_invoke_command("binary", &values(&["encode", "h", "ABC"]))
            .unwrap();
        assert_eq!(abbreviated.code, Code::Error, "{dialect}");
        assert_eq!(
            &*abbreviated.result.to_str(),
            "unknown subcommand \"h\": must be base64, hex, or uuencode",
            "{dialect}",
        );
        vm.register("replacement", |_vm, _args| ok(Value::string("CUSTOM")));
        let configured = vm
            .try_invoke_command(
                "namespace",
                &values(&[
                    "ensemble",
                    "configure",
                    "::tcl::binary::encode",
                    "-map",
                    "hex ::replacement",
                ]),
            )
            .unwrap();
        assert_eq!(configured.code, Code::Ok, "{dialect}");
        let custom = vm
            .try_invoke_command("binary", &values(&["encode", "hex", "ABC"]))
            .unwrap();
        assert_eq!(custom.code, Code::Ok, "{dialect}");
        assert_eq!(&*custom.result.to_str(), "CUSTOM", "{dialect}");
        let private = vm
            .try_invoke_command("::tcl::binary::encode::hex", &values(&["ABC"]))
            .unwrap();
        assert_eq!(&*private.result.to_str(), "414243", "{dialect}");
    }
}
