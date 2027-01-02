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
  description = "Language server, command line and MCP server for Tcl";

  # Fetched by git and by tarball, so neither input needs the GitHub API.
  inputs = {
    nixpkgs.url = "https://channels.nixos.org/nixos-unstable/nixexprs.tar.xz";
    rust-overlay = {
      url = "git+https://github.com/oxalica/rust-overlay?ref=master&shallow=1";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      inherit (nixpkgs) lib;

      forAllSystems =
        f:
        lib.genAttrs [
          "x86_64-linux"
          "aarch64-linux"
          "aarch64-darwin"
        ] (system: f (nixpkgs.legacyPackages.${system}.extend (import rust-overlay)));

      # A flake can't see tags. tag.sh requires this manifest to name the release.
      version = (lib.importTOML ./editors/zed/extension.toml).version;
      gitHash =
        if self ? rev then
          lib.substring 0 8 self.rev
        else if self ? dirtyRev then
          "${lib.substring 0 8 self.dirtyRev}.dirty"
        else
          "unknown";
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          programs = pkgs.callPackage ./packaging/nix/programs.nix { inherit version gitHash; };
        in
        {
          inherit (programs) tcl tcl-lsp-server tcl-mcp;
          default = programs.all;
          vscode-extension = pkgs.callPackage ./packaging/nix/vscode-extension.nix {
            inherit version gitHash;
            inherit (programs) src rustToolchain tcl-lsp-server;
          };
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
