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

# The released programs, each from a Cargo call of its own, as a release does it.
{
  lib,
  applyPatches,
  cmake,
  fetchzip,
  makeRustPlatform,
  perl,
  rust-bin,
  symlinkJoin,
  version,
  gitHash,
}:
let
  root = ../..;

  # The pins of the release builds: plain KEY=VALUE lines.
  buildInputs = lib.pipe (root + "/scripts/release/build-inputs.env") [
    builtins.readFile
    (lib.splitString "\n")
    (map (builtins.match "([A-Z0-9_]+)=(.*)"))
    (lib.filter (pair: pair != null))
    (map (pair: lib.nameValuePair (lib.head pair) (lib.last pair)))
    lib.listToAttrs
  ];

  rustVersion = buildInputs.RUSTUP_TOOLCHAIN;
  rustToolchain =
    (rust-bin.stable.${rustVersion}
      or (throw "flake.lock has no Rust ${rustVersion}: run 'nix flake update rust-overlay'")
    ).minimal;
  rustPlatform = makeRustPlatform {
    cargo = rustToolchain;
    rustc = rustToolchain;
  };

  # Nix's git fetchers refuse the SHA-256 commits of these repositories.
  fetchSource =
    name: entry:
    let
      pin = lib.trim (builtins.readFile (root + "/rust/${name}.rev"));
    in
    assert lib.assertMsg (
      entry.rev == pin
    ) "packaging/nix/sources.json is stale for ${name}: run 'make update-nix-sources'";
    fetchzip {
      name = "${name}-${lib.substring 0 12 pin}";
      url = "https://github.com/bitwisecook/${name}/archive/${pin}.tar.gz";
      inherit (entry) hash;
    };
  sources = lib.mapAttrs fetchSource (lib.importJSON ./sources.json);

  # The checkout as 'make ensure-bigip-control-rs' leaves it.
  src = applyPatches {
    name = "tcl-lsp-source";
    src = lib.fileset.toSource {
      inherit root;
      # No program reads these, so a change to them compiles nothing again.
      fileset = lib.fileset.difference root (
        lib.fileset.unions [
          (root + "/.github")
          (root + "/flake.lock")
          (root + "/flake.nix")
          (root + "/packaging")
        ]
      );
    };
    postPatch = ''
      mkdir -p rust/.deps
      ${lib.concatLines (
        lib.mapAttrsToList (name: path: "cp -r --no-preserve=mode ${path} rust/.deps/${name}") sources
      )}
    '';
  };

  meta = {
    homepage = "https://github.com/bitwisecook/tcl-lsp";
    license = lib.licenses.agpl3Plus;
    platforms = lib.platforms.unix;
  };

  program =
    {
      package,
      binary,
      description,
    }:
    rustPlatform.buildRustPackage {
      pname = binary;
      inherit version src;
      cargoLock.lockFile = root + "/Cargo.lock";
      cargoBuildFlags = [
        "--package"
        package
      ];

      # Use the C libraries that Cargo.lock pins, as the releases do.
      dontCargoUseSystemLibs = true;

      # AWS-LC builds with CMake.
      nativeBuildInputs = [
        cmake
        perl
      ];
      dontUseCmakeConfigure = true;

      env = {
        TCL_LSP_VERSION = version;
        GIT_HASH = gitHash;
        inherit (buildInputs) CARGO_PROFILE_RELEASE_TRIM_PATHS;
      };

      postInstall = ''
        install -Dm644 -t $out/share/doc/tcl-lsp LICENSE THIRD-PARTY-NOTICES.txt
      '';

      # CI runs the workspace's tests.
      doCheck = false;
      meta = meta // {
        inherit description;
        mainProgram = binary;
      };
    };

  programs = {
    tcl = program {
      package = "tcl-cli";
      binary = "tcl";
      description = "Command line to lint, format, test and compile Tcl";
    };
    tcl-lsp-server = program {
      package = "tcl-lsp-server";
      binary = "tcl-lsp-server";
      description = "Language server for Tcl, F5 iRules and EDA scripts";
    };
    tcl-mcp = program {
      package = "tcl-mcp";
      binary = "tcl-mcp";
      description = "MCP server with the Tcl analysis tools";
    };
  };
in
programs
// {
  inherit src rustToolchain;
  all = symlinkJoin {
    name = "tcl-lsp-${version}";
    paths = lib.attrValues programs;
    meta = meta // {
      description = "Language server, command line and MCP server for Tcl";
      mainProgram = "tcl";
    };
  };
}
