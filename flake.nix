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
  description = "A language server and toolchain for Tcl";

  inputs.nixpkgs.url = "https://channels.nixos.org/nixos-unstable/nixexprs.tar.xz";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      forEachSystem =
        build:
        lib.genAttrs [
          "x86_64-linux"
          "aarch64-linux"
          "aarch64-darwin"
        ] (system: build nixpkgs.legacyPackages.${system});
      package =
        pkgs: pkgs.callPackage ./nix/package.nix { revision = self.rev or self.dirtyRev or ""; };
    in
    {
      packages = forEachSystem (pkgs: {
        default = package pkgs;
      });

      apps = forEachSystem (
        pkgs:
        lib.genAttrs [ "tcl" "tcl-lsp-server" "tcl-mcp" ] (name: {
          type = "app";
          program = lib.getExe' (package pkgs) name;
          meta.description = "Run ${name}";
        })
      );

      overlays.default = final: _: { tcl-lsp = package final; };

      devShells = forEachSystem (pkgs: {
        default = pkgs.mkShell {
          inputsFrom = [ (package pkgs) ];
          packages = [ pkgs.tcl-9_0 ];
        };
      });
    };
}
