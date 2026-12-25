# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

{
  lib,
  aws-lc,
  fetchzip,
  installShellFiles,
  makeBinaryWrapper,
  pkg-config,
  rust_1_100,
  sqlite,
  versionCheckHook,
  revision,
}:

let
  root = ../.;
  # The editor manifest is the one file a release writes its version into.
  version = (lib.importTOML (root + "/editors/zed/extension.toml")).version;

  # The crates `scripts/dev/sync-bigip-control-rs.sh` fetches. An xtask test
  # keeps these pins equal to `rust/*.rev`.
  dependencies = lib.mapAttrs (
    name:
    { rev, hash }:
    fetchzip {
      name = "${name}-${rev}";
      url = "https://github.com/bitwisecook/${name}/archive/${rev}.tar.gz";
      inherit hash;
    }
  ) (lib.importJSON ./dependencies.json);
in
rust_1_100.packages.stable.rustPlatform.buildRustPackage {
  pname = "tcl-lsp";
  inherit version;

  src = lib.cleanSource root;
  cargoLock.lockFile = root + "/Cargo.lock";

  postUnpack = ''
    mkdir -p "$sourceRoot/rust/.deps"
  ''
  + lib.concatStrings (
    lib.mapAttrsToList (name: path: ''
      cp -r --no-preserve=mode ${path} "$sourceRoot/rust/.deps/${name}"
    '') dependencies
  );

  nativeBuildInputs = [
    installShellFiles
    makeBinaryWrapper
    pkg-config
  ];

  # nixpkgs has every Rust package link its own AWS-LC and SQLite.
  buildInputs = [
    aws-lc
    sqlite
  ];

  env = {
    TCL_LSP_VERSION = version;
    GIT_HASH = lib.substring 0 40 revision;
  };

  # nixpkgs can be a patch release of Rust behind `rust-version`.
  cargoBuildFlags = [ "--ignore-rust-version" ] ++ lib.concatMap (name: [ "--package=${name}" ]) [
    "tcl-cli"
    "tcl-lsp-server"
    "tcl-mcp"
  ];

  # The test suite needs a tclsh of every release; the Makefile runs it.
  doCheck = false;

  postInstall = ''
    install -Dm644 -t $out/share/tcl-lsp/specs specs/*.tclspec
    for program in tcl tcl-lsp-server tcl-mcp; do
      wrapProgram $out/bin/$program \
        --set-default TCL_LSP_SPEC_PACK_DIR $out/share/tcl-lsp/specs
    done
    installShellCompletion --cmd tcl \
      --bash <($out/bin/tcl completion bash) \
      --fish <($out/bin/tcl completion fish) \
      --zsh <($out/bin/tcl completion zsh)
  '';

  doInstallCheck = true;
  nativeInstallCheckInputs = [ versionCheckHook ];

  meta = {
    description = "Language server and toolchain for Tcl";
    homepage = "https://github.com/bitwisecook/tcl-lsp";
    license = lib.licenses.agpl3Plus;
    mainProgram = "tcl";
    platforms = lib.platforms.unix;
  };
}
