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

# The VS Code extension, packaged by the Makefile as the platform's .vsix.
{
  lib,
  stdenv,
  clang,
  fetchurl,
  hostname,
  importNpmLock,
  nodejs_26,
  perl,
  python3,
  rsync,
  rustPlatform,
  unzip,
  vscode-utils,
  buildPackages,
  src,
  rustToolchain,
  tcl-lsp-server,
  version,
  gitHash,
}:
let
  root = ../..;
  target = "wasm32-unknown-unknown";
  rust = rustToolchain.override { targets = [ target ]; };

  platform =
    {
      x86_64-linux = "linux-x64";
      aarch64-linux = "linux-arm64";
      aarch64-darwin = "darwin-arm64";
    }
    .${stdenv.hostPlatform.system};
  triple = stdenv.hostPlatform.rust.rustcTarget;

  nodeModules =
    directory:
    importNpmLock.buildNodeModules {
      npmRoot = root + "/${directory}";
      nodejs = nodejs_26;
      derivationArgs = {
        npmFlags = [ "--ignore-scripts" ];
      };
    };
  studioWeb = "rust/tcl-spec-studio/web";

  # The generated glue works only with the tool of the same version.
  lockedVersion =
    lockFile: name:
    (lib.findFirst (
      package: package.name == name
    ) (throw "no ${name} in ${toString lockFile}") (lib.importTOML lockFile).package).version;
  wasmBindgen =
    buildPackages."wasm-bindgen-cli_${
      lib.replaceStrings [ "." ] [ "_" ] (
        lockedVersion (root + "/rust/tcl-lsp-server-wasm/Cargo.lock") "wasm-bindgen"
      )
    }";

  # Each WASM crate is a workspace of its own, with its own lockfile.
  vendor = crate: rustPlatform.importCargoLock { lockFile = root + "/rust/${crate}/Cargo.lock"; };
  useVendor = crate: ''
    mkdir -p rust/${crate}/.cargo
    substitute ${vendor crate}/.cargo/config.toml rust/${crate}/.cargo/config.toml \
      --replace-fail cargo-vendor-dir ${vendor crate}
  '';

  webAssets = stdenv.mkDerivation {
    pname = "tcl-lsp-web-assets";
    inherit version src;
    nativeBuildInputs = [
      nodejs_26
      python3
      rust
      wasmBindgen
    ];
    env = {
      CC_wasm32_unknown_unknown = lib.getExe clang.cc;
      TCL_LSP_VERSION = version;
      GIT_HASH = gitHash;
    };
    postPatch = ''
      patchShebangs scripts rust/tcl-lsp-server-wasm rust/tcl-spec-studio-wasm
      ${useVendor "tcl-lsp-server-wasm"}
      ${useVendor "tcl-spec-studio-wasm"}
      cp -r --no-preserve=mode ${nodeModules studioWeb}/node_modules ${studioWeb}/node_modules
      chmod -R +x ${studioWeb}/node_modules
    '';
    buildPhase = ''
      runHook preBuild
      export HOME=$TMPDIR
      (cd ${studioWeb} && npm run build)
      bash rust/tcl-lsp-server-wasm/build-wasm.sh
      bash rust/tcl-spec-studio-wasm/build-wasm.sh
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      mkdir -p $out
      cp -r rust/tcl-lsp-server-wasm/dist $out/lsp-server
      cp -r rust/tcl-spec-studio-wasm/dist $out/spec-studio
      runHook postInstall
    '';
    dontFixup = true;
  };

  # The Makefile owns this pin.
  makeVariable =
    name:
    lib.pipe (root + "/Makefile") [
      builtins.readFile
      (lib.splitString "\n")
      (lib.findFirst (lib.hasPrefix "${name} ") (throw "no ${name} in the Makefile"))
      (builtins.match "[^=]*= *(.*)")
      lib.head
    ];
  mermaid = fetchurl {
    url = "https://cdn.jsdelivr.net/npm/${makeVariable "MERMAID_PACKAGE"}@${makeVariable "MERMAID_VERSION"}/dist/mermaid.tiny.js";
    sha256 = makeVariable "MERMAID_SHA256";
  };

  vsix = stdenv.mkDerivation {
    name = "tcl-lsp-${version}.vsix";
    inherit src;
    nativeBuildInputs = [
      hostname
      nodejs_26
      perl
      python3
      rsync
      unzip
    ];
    postPatch = ''
      patchShebangs scripts
      cp -r --no-preserve=mode ${nodeModules "editors/vscode"}/node_modules editors/vscode/node_modules
      chmod -R +x editors/vscode/node_modules
      cp -r --no-preserve=mode ${webAssets}/lsp-server rust/tcl-lsp-server-wasm/dist
      cp -r --no-preserve=mode ${webAssets}/spec-studio rust/tcl-spec-studio-wasm/dist
      cp ${mermaid} rust/tcl-cli/gui/mermaid.tiny.js
      install -Dm755 ${tcl-lsp-server}/bin/tcl-lsp-server \
        target/${triple}/release/tcl-lsp-server
      mkdir -p build/stamps
      touch build/stamps/npm-install
    '';
    buildPhase = ''
      runHook preBuild
      export HOME=$TMPDIR
      make --old-file=spec-studio-wasm _package-vsix-standalone \
        SHELL=${stdenv.shell} VERSION=${version} VSCE_TARGET=${platform} \
        BUNDLED_TARGETS=${triple} VSIX_FILE=$PWD/extension.vsix
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      install -Dm644 extension.vsix $out
      runHook postInstall
    '';
    dontFixup = true;
  };
in
# A link, because Nix finds no dependencies inside a .vsix.
vscode-utils.buildVscodeExtension {
  pname = "tcl-lsp";
  inherit version;
  src = vsix;
  vscodeExtPublisher = "bitwisecook";
  vscodeExtName = "tcl-lsp";
  vscodeExtUniqueId = "bitwisecook.tcl-lsp";
  postInstall = ''
    server=$out/share/vscode/extensions/bitwisecook.tcl-lsp/server
    rm -r "$server"
    mkdir -p "$server/${platform}"
    ln -s ${lib.getExe tcl-lsp-server} "$server/${platform}/tcl-lsp-server"
  '';
  passthru = { inherit vsix webAssets; };
  meta = {
    description = "Tcl, F5 iRules and EDA support for VS Code";
    homepage = "https://github.com/bitwisecook/tcl-lsp";
    license = lib.licenses.agpl3Plus;
  };
}
