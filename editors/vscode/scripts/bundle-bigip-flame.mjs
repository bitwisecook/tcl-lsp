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

import { build } from "esbuild";
import { readFile, readdir, writeFile } from "node:fs/promises";
import { join } from "node:path";

const { metafile } = await build({
  entryPoints: ["src/bigipFlame.mjs"],
  bundle: true,
  platform: "browser",
  target: "es2020",
  format: "iife",
  loader: { ".css": "empty" },
  minify: true,
  outfile: "out/bigip-flame-webview.js",
  banner: { js: "/*! Third-party licences: bigip-flame-webview.LICENSE.txt */" },
  metafile: true,
});

const packages = new Set();
for (const input of Object.keys(metafile.inputs)) {
  const parts = input.split(/[\\/]/);
  const index = parts.lastIndexOf("node_modules");
  if (index >= 0) {
    const segments = parts[index + 1].startsWith("@") ? 3 : 2;
    packages.add(join(...parts.slice(0, index + segments)));
  }
}

const licences = [];
for (const directory of [...packages].sort()) {
  const { name, version } = JSON.parse(await readFile(join(directory, "package.json"), "utf8"));
  const files = (await readdir(directory))
    .filter((file) => /^(licen[cs]e|notice|copying)(\.|$)/i.test(file))
    .sort();
  if (files.length === 0) {
    throw new Error(`Missing licence for ${name}@${version}`);
  }

  for (const file of files) {
    const contents = await readFile(join(directory, file), "utf8");
    licences.push(`${name}@${version} ${file}\n\n${contents.trim()}`);
  }
}
await writeFile("out/bigip-flame-webview.LICENSE.txt", licences.join("\n\n") + "\n");
