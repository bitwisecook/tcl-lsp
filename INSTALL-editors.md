# Editor installation

Install the editor-specific artefact from
[GitHub Releases](https://github.com/bitwisecook/tcl-lsp/releases/latest).

The server is a self-contained native `tcl-lsp-server` binary. The VS Code
`.vsix` and the JetBrains `.zip`
each bundle one binary per platform (macOS/Linux/Windows on x64 and
arm64, plus Linux riscv64) and run the one matching your machine. The
Sublime Text package and the Zed extension download the matching binary
on first use.

The Linux binaries need glibc 2.28+ (x86_64, arm64) or 2.35+ (riscv64).
Alpine and other non-glibc systems, and any architecture outside those seven,
can run the WebAssembly build instead — see
[No prebuilt binary for your platform?](#no-prebuilt-binary-for-your-platform)

The standalone editors (Neovim, Emacs, Helix, and any other LSP-capable
editor) need the `tcl-lsp-server-<target-triple>` binary from
[Releases](https://github.com/bitwisecook/tcl-lsp/releases/latest) — see
[The server binary](#the-server-binary) below.

| Editor | Artefact | Install |
|--------|----------|---------|
| [VS Code](#vs-code) | `tcl-lsp-vscode-<v>-universal.vsix` (manual) or an auto-selected platform package | `code --install-extension`, or VS Code Marketplace |
| [Cursor / Windsurf / VSCodium / Theia / code-server / Gitpod / Codespaces](#vs-code) | `tcl-lsp-vscode-<v>-universal.vsix` | Sideload the `.vsix` (`code --install-extension` style), or Open VSX |
| [Sublime Text](#sublime-text) | `LSP-Tcl.sublime-package` | Package Control: install **LSP** and **LSP-Tcl**, or copy the helper into `Installed Packages/` |
| [JetBrains](#jetbrains) | `tcl-lsp-jetbrains-<v>.zip` | Settings > Plugins > Install from Disk |
| [Neovim](#neovim) | `tcl-lsp-server-<triple>` | Lua config |
| [Emacs](#emacs) | `tcl-lsp-server-<triple>` | eglot / lsp-mode |
| [Helix](#helix) | `tcl-lsp-server-<triple>` | `languages.toml` |
| [Zed](#zed) | extension registry | `zed: extensions` |

**[VS Code-compatible editors](#vs-code-compatible-editors)** (Cursor,
Windsurf, VSCodium, code-server, Gitpod, Codespaces, Eclipse Theia)
install the same `.vsix` unchanged.

**[VS Code for the Web](#vs-code-for-the-web)** (vscode.dev, github.dev)
runs the same extension in the browser, against a WebAssembly build of the
language server — nothing is installed on the machine and no binary runs.

**[Other LSP-capable editors](#other-lsp-capable-editors)** (Vim,
Kate, Kakoune, Notepad++, Geany, Lite XL, micro, CudaText,
JupyterLab) point a generic LSP client at the `tcl-lsp-server` binary.

On Nix, [the flake](docs/kcs/kcs-howto-install-with-nix.md) has both the server
and the VS Code extension.

## The server binary

Skip this section for VS Code, VS Code-compatible editors, JetBrains,
Sublime Text, and Zed — those all obtain the server for you.

Every other editor needs the `tcl-lsp-server` binary on the host. Download
the asset for your platform from
[Releases](https://github.com/bitwisecook/tcl-lsp/releases/latest); assets
are named `tcl-lsp-server-<target-triple>` (`.exe` on Windows), with no
version in the filename.

| Platform | Asset |
|---|---|
| macOS arm64 | `tcl-lsp-server-aarch64-apple-darwin` |
| macOS x86_64 | `tcl-lsp-server-x86_64-apple-darwin` |
| Linux x86_64 | `tcl-lsp-server-x86_64-unknown-linux-gnu` |
| Linux arm64 | `tcl-lsp-server-aarch64-unknown-linux-gnu` |
| Linux riscv64 | `tcl-lsp-server-riscv64gc-unknown-linux-gnu` |
| Windows x86_64 | `tcl-lsp-server-x86_64-pc-windows-msvc.exe` |
| Windows arm64 | `tcl-lsp-server-aarch64-pc-windows-msvc.exe` |

For macOS on Apple silicon:

```sh
base=https://github.com/bitwisecook/tcl-lsp/releases/latest/download
curl -fLO "$base/tcl-lsp-server-aarch64-apple-darwin"
install -m 0755 tcl-lsp-server-aarch64-apple-darwin ~/bin/tcl-lsp-server
```

Verify it against the release `SHA256SUMS` (see
[INSTALL-cli.md](INSTALL-cli.md#verify-downloads)), then use
`~/bin/tcl-lsp-server` as the command in the snippets below. The examples
use that path throughout; substitute your own.

## No prebuilt binary for your platform?

The release also carries `tcl-lsp-server-wasi.wasm` — the same language
server, compiled to WebAssembly (WASI). It speaks ordinary stdio LSP, so any
editor that can run a command works with it; you supply the WebAssembly
runtime. [wasmtime](https://wasmtime.dev/) is the one this project tests
against.

```sh
base=https://github.com/bitwisecook/tcl-lsp/releases/latest/download
curl -fLO "$base/tcl-lsp-server-wasi.wasm"
install -m 0644 tcl-lsp-server-wasi.wasm ~/bin/tcl-lsp-server-wasi.wasm
```

Grant it the project root and run it:

```sh
wasmtime run --dir /path/to/project ~/bin/tcl-lsp-server-wasi.wasm
```

`--dir` is not optional, and **the path must be absolute**. A WASI program sees
only the directories the host grants it, and it sees them under the guest path
`--dir` names. Editors send absolute `file:///…` URIs, so a relative preopen
cannot match one: `--dir .` grants a directory the guest knows as `.`, and every
`file:///path/to/project/x.tcl` the editor sends then resolves to nothing —
no folder scan, no `source` resolution, no cross-file navigation, silently.
`--dir /path/to/project` maps the directory at its real absolute path, and the
URIs line up.

### A wrapper script for editors

Both editor configurations below are static files: they cannot compute the
project root, and the one thing they could hardcode — `.` — is the form that
does not work. So point them at a one-line wrapper that resolves it at launch:

```sh
cat > ~/bin/tcl-lsp-server-wasi <<'EOF'
#!/bin/sh
exec wasmtime run --dir "$PWD" "$HOME/bin/tcl-lsp-server-wasi.wasm"
EOF
chmod +x ~/bin/tcl-lsp-server-wasi
```

`$PWD` is absolute, and an editor launches its language server with the working
directory it was started in — so start the editor from the project root. If you
work on one fixed project, hardcode its path in the wrapper instead and start
the editor from anywhere.

**Helix** (`~/.config/helix/languages.toml`):

```toml
[language-server.tcl-lsp]
command = "/home/you/bin/tcl-lsp-server-wasi"

[[language]]
name = "tcl"
scope = "source.tcl"
file-types = ["tcl", "tk", "itcl", "tm", "irul", "irule", "iapp", "iappimpl", "impl", "exp", "apl", "test", "irules", "expect", "tmsh", "tclspec", "sslictcl"]
language-servers = ["tcl-lsp"]
```

**Neovim** (`~/.config/nvim/lsp/tcl_lsp.lua`):

```lua
return {
  cmd = { vim.fn.expand('~/bin/tcl-lsp-server-wasi') },
  filetypes = { 'tcl' },
  root_markers = { 'tclpkg.tcl', '.git' },
  settings = { tclLsp = { dialect = 'tcl8.6' } },
}
```

Neovim can skip the wrapper and name the root itself, which is the more precise
form when you open several projects in one session:

```lua
local root = vim.fs.root(0, { 'tclpkg.tcl', '.git' }) or vim.uv.cwd()
return {
  cmd = {
    'wasmtime', 'run', '--dir', root,
    vim.fn.expand('~/bin/tcl-lsp-server-wasi.wasm'),
  },
  filetypes = { 'tcl' },
  root_markers = { 'tclpkg.tcl', '.git' },
  settings = { tclLsp = { dialect = 'tcl8.6' } },
}
```

**VS Code** needs none of this. The `-universal` `.vsix` already carries the
module and falls back to it automatically when it has no native binary for your
platform — see [VS Code](#vs-code). It mounts your workspace folders itself.

## VS Code

Install from the VS Code Marketplace
(<https://marketplace.visualstudio.com/items?itemName=bitwisecook.tcl-lsp>),
which serves a small package containing only your platform's binary
automatically, or download and sideload the `-universal` package (bundles
every platform in one file, so it works regardless of your OS/architecture):

```sh
code --install-extension ~/Downloads/tcl-lsp-vscode-<v>-universal.vsix
```

Configure under **Settings > Extensions > Tcl**. The extension ships a
native `tcl-lsp-server` binary for your platform and launches it
automatically; to run a local build instead, point `tclLsp.rustServerPath`
at a `tcl-lsp-server` binary or `tclLsp.serverPath` at a checkout.

The `-universal` package works on **any** architecture, including ones with no
prebuilt binary: it also carries the WebAssembly server, and falls back to it
when no native binary matches. That fallback needs a WebAssembly runtime, so
the first time it is used the extension offers to install Microsoft's
[WASM WASI Core](https://marketplace.visualstudio.com/items?itemName=ms-vscode.wasm-wasi-core)
extension. It is a one-time prompt and only ever appears on a platform with no
native binary; nothing is installed on the platforms that have one.

### VS Code for the Web

The extension also runs in a **browser** extension host — <https://vscode.dev>,
github.dev (press `.` on any GitHub repository), and any other deployment that
runs extensions in the browser rather than in Node. Install it from the
Extensions panel exactly as you would on the desktop; the Marketplace flags web
support automatically, and no `tcl-lsp-server` binary is downloaded or run.

The language server there is the same analyser, compiled to WebAssembly and
running in a Web Worker in the page. Nothing leaves the browser: the wasm
module and its assets are part of the extension, and the extension makes no
network request of its own.

Sideloading works too, and the **untargeted `-universal` package is the web
package** — one manifest declares both entry points, so every VSIX flavour
carries the browser server; the untargeted one is what a host with no platform
match installs.

What differs from the desktop:

- **Desktop-only features.** Runtime validation and the test panel (they run
  `tclsh`), the compiler explorer, the spec studio, the Tk preview, "Copy file
  as base64", the package scaffolder, and the `@irule` / `@tcl` / `@tk` chat
  participants need a process or a filesystem. Invoking one on the web reports
  which, rather than failing obscurely — the commands show a message naming
  the reason, and the chat participants answer in the chat with theirs.
- **Diagnostics can appear on non-file documents.** A web workspace has no
  single URI scheme to pin to, so Tcl documents are matched on *any* scheme.
  A side effect is that a Tcl file opened from another provider — the original
  side of a diff, say — is analysed too. Set
  `tclLsp.suppressDiagnosticsInDiffEditors` if you would rather diff views
  stayed clean.
- **Cross-file analysis is limited on a virtual workspace.** The browser server
  has no filesystem, so the extension reads the workspace itself and hands the
  files to the server. That transfer only carries files on the `file:`
  scheme, and github.dev / vscode.dev serve a repository on a virtual one
  (`vscode-vfs:`) — so on those hosts each open file is analysed in full, while
  results that depend on *un-opened* files (a definition in a sibling, the
  package database, workspace symbols) are not available. The
  `Tcl Language Server` output channel says so explicitly at startup.
- **A budget on what is read.** `tclLsp.web.workspaceSync.maxFiles` (2000),
  `.maxTotalBytes` (32 MiB), and `.maxFileBytes` (2 MiB) bound the startup
  sweep. Nothing is dropped silently — every skipped file is named in the
  output channel, with the setting to raise.
- **Trust.** The extension declares `untrustedWorkspaces: limited`: analysis
  itself is safe, but the settings that choose *which program* the desktop side
  launches (`tclLsp.serverPath`, `tclLsp.rustServerPath`,
  `tclLsp.runtimeValidation.*`, `tclLsp.testing.shellPath`) and where it reads from (`tclLsp.libraryPaths`,
  `tclLsp.specPacks`, `tclLsp.packageManager.*`) are ignored until you trust
  the workspace. A spec pack the workspace carries still loads its
  declarations, but its hook bodies stay dormant until then
  ([why a pack hook is dormant](docs/kcs/kcs-qa-why-is-my-pack-hook-dormant.md)).

To run the web build from a checkout:

```sh
make lsp-server-wasm                       # build the browser language server
cd editors/vscode && npm run test:web      # headless smoke test over testFixture
```

`npm run test:web` drives [`@vscode/test-web`](https://www.npmjs.com/package/@vscode/test-web),
which downloads a VS Code web build and a Playwright Chromium. On a machine
that already has Playwright's browsers elsewhere, point at them with
`PLAYWRIGHT_BROWSERS_PATH=/path/to/browsers` instead of downloading again.

## Sublime Text

Requires Sublime Text 4 (build 4107+).

Install the **LSP** and **LSP-Tcl** packages through Package Control. LSP-Tcl
is registered in the SublimeLSP helper repository and resolves the
`LSP-Tcl.sublime-package` asset attached to each stable tcl-lsp release.

For the manual sideload path, download `LSP-Tcl.sublime-package` from
[Releases](https://github.com/bitwisecook/tcl-lsp/releases/latest) and
drop it, name unchanged, into your Installed Packages directory
(pre-release tags ship it as `LSP-Tcl-prerelease.sublime-package`, which
must be renamed to `LSP-Tcl.sublime-package` before it is copied):

```sh
# macOS:   ~/Library/Application Support/Sublime Text/Installed Packages/
# Linux:   ~/.config/sublime-text/Installed Packages/
# Windows: %APPDATA%\Sublime Text\Installed Packages\
```

Sublime Text's built-in `TCL` package provides syntax highlighting and
snippets. LSP-Tcl adds language-server features; the first Tcl file you open
downloads the `tcl-lsp-server` build for your platform into LSP's package
storage, verified against the digest pinned in the helper. To use a server you
manage yourself, set `server_path` under **Preferences > Package Settings >
LSP > Servers > LSP-Tcl**.

The package ships no key bindings, custom commands, syntax, completions, or
snippets. Use the base LSP commands and Sublime's built-in Tcl resources.

## JetBrains

Requires IntelliJ IDEA 2025.3+ or another JetBrains IDE with LSP support.
IntelliJ IDEA and PyCharm work without a subscription; IntelliJ IDEA
open-source builds and Android Studio are not supported.

**Settings > Plugins > gear icon > Install Plugin from Disk…**,
select the zip, restart. Configure under **Settings > Tools > Tcl
Language Server**.

## Neovim

Install the server binary at `~/bin/tcl-lsp-server` (see
[The server binary](#the-server-binary)).

`~/.config/nvim/lsp/tcl_lsp.lua`:

```lua
return {
  cmd = { vim.fn.expand('~/bin/tcl-lsp-server') },
  filetypes = { 'tcl' },
  settings = { tclLsp = { dialect = 'tcl8.6' } },
}
```

`init.lua`:

```lua
vim.filetype.add({ extension = {
  -- <generated: install-neovim-extensions>
  tcl = 'tcl', tk = 'tcl', itcl = 'tcl', tm = 'tcl', irul = 'tcl',
  irule = 'tcl', iapp = 'tcl', iappimpl = 'tcl', impl = 'tcl', exp = 'tcl',
  apl = 'tcl', test = 'tcl', irules = 'tcl', expect = 'tcl', tmsh = 'tcl',
  tclspec = 'tcl', sslictcl = 'tcl',
  -- </generated>
}})
vim.lsp.enable('tcl_lsp')
```

See [editors/neovim/README.md](editors/neovim/README.md) for
nvim-lspconfig and autocommand variants.

## Emacs

**eglot** (Emacs 29+):

```elisp
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs
               '(tcl-mode . ("~/bin/tcl-lsp-server"))))
(add-hook 'tcl-mode-hook #'eglot-ensure)
```

**lsp-mode**:

```elisp
(with-eval-after-load 'lsp-mode
  (lsp-register-client
   (make-lsp-client
    :new-connection (lsp-stdio-connection
                     '("~/bin/tcl-lsp-server"))
    :activation-fn (lsp-activate-on "tcl")
    :server-id 'tcl-lsp)))
(add-hook 'tcl-mode-hook #'lsp)
```

## Helix

`~/.config/helix/languages.toml`:

```toml
[language-server.tcl-lsp]
command = "/home/you/bin/tcl-lsp-server"

[[language]]
name = "tcl"
scope = "source.tcl"
file-types = ["tcl", "tk", "itcl", "tm", "irul", "irule", "iapp", "iappimpl", "impl", "exp", "apl", "test", "irules", "expect", "tmsh", "tclspec", "sslictcl"]
language-servers = ["tcl-lsp"]
```

## Zed

Command Palette > **`zed: extensions`** > search **Tcl**. The
extension auto-downloads the LSP server on first use.

## VS Code-compatible editors

These editors load the VS Code `.vsix` unchanged. Download the
`-universal` package, `tcl-lsp-vscode-<v>-universal.vsix` (it bundles
every platform's binary in one file) from
[Releases](https://github.com/bitwisecook/tcl-lsp/releases/latest)
and install with the editor's own CLI.

| Editor | Install command |
|--------|-----------------|
| **Cursor** | `cursor --install-extension ~/Downloads/tcl-lsp-vscode-<v>-universal.vsix` |
| **Windsurf** | `windsurf --install-extension ~/Downloads/tcl-lsp-vscode-<v>-universal.vsix` |
| **VSCodium** | `codium --install-extension ~/Downloads/tcl-lsp-vscode-<v>-universal.vsix` |
| **code-server** (Coder) | Drag-drop into the Extensions side panel, or `code-server --install-extension <path>` |
| **GitHub Codespaces** | Extensions side panel > `...` > **Install from VSIX…** |
| **Gitpod** | Same as Codespaces — open the workspace and install from VSIX |
| **Eclipse Theia** | Extensions side panel > **Install from VSIX…** |

Settings UI, keybindings, and the compiler-explorer / Tk preview
panels behave the same as in VS Code itself; the bundled native
`tcl-lsp-server` binary is used automatically.

The extension is also published to **Open VSX**
(<https://open-vsx.org/extension/bitwisecook/tcl-lsp>), the registry
code-server, openvscode-server, Gitpod, and Theia point at by default —
install `tcl-lsp` from their Extensions panel instead of sideloading.

## Workspace index persistence

For desktop editors, the native server can reuse its workspace index across
restarts. Use **Workspace Scan: Persist Index** in VS Code or **Reuse index
across restarts** in JetBrains. All editors can opt in through the user
`config.ini` or project `.tcl-lsp.ini`. Set the cache limits there or under
`tclLsp.workspaceScan.cacheLimits` in editor settings.
[Editor commands and cache settings](docs/kcs/kcs-howto-reuse-the-workspace-index.md)

## Other LSP-capable editors

These editors have a built-in or third-party generic LSP client.
Install the `tcl-lsp-server` binary somewhere stable (the examples below
use `~/bin/tcl-lsp-server` — see [The server binary](#the-server-binary))
and paste the snippet into the editor's config.

If your client supports code actions, set `indexCodeActions` to `true` in
the language server's LSP initialization options. The Tcl buffer's code
action menu then offers index status, clear, rebuild, and issue reports.
Use the reported file path in clients that cannot open the status or
report directly. The cache also has terminal commands.
[Index commands](docs/kcs/kcs-howto-reuse-the-workspace-index.md#clear-or-rebuild-indexes)

### Vim (classic, non-Neovim)

**vim-lsp** (`prabirshrestha/vim-lsp`) in `~/.vimrc`:

```vim
if executable(expand('~/bin/tcl-lsp-server'))
    augroup tcl_lsp_register
        au!
        au User lsp_setup call lsp#register_server({
            \ 'name': 'tcl-lsp',
            \ 'cmd': {server_info->[expand('~/bin/tcl-lsp-server')]},
            \ 'allowlist': ['tcl'],
            \ 'workspace_config': {'tclLsp': {'dialect': 'tcl8.6'}},
            \ })
    augroup END
endif

au BufRead,BufNewFile *.tcl,*.tk,*.itcl,*.tm,*.irul,*.irule,*.iapp,*.iappimpl,*.impl,*.exp,*.apl,*.test,*.irules,*.expect,*.tmsh,*.tclspec,*.sslictcl set filetype=tcl
```

**coc.nvim** (`neoclide/coc.nvim`) in `coc-settings.json`
(`:CocConfig`):

```json
{
  "languageserver": {
    "tcl-lsp": {
      "command": "/home/you/bin/tcl-lsp-server",
      "filetypes": ["tcl"],
      "settings": { "tclLsp": { "dialect": "tcl8.6" } }
    }
  }
}
```

`coc.nvim` only starts the server once Vim's `filetype` is already
`tcl`, so add the same extension mapping as the vim-lsp block to
`~/.vimrc` (otherwise `.irul`, `.irule`, `.iapp`, `.iappimpl`, and
`.impl` files won't trigger the server):

```vim
au BufRead,BufNewFile *.tcl,*.tk,*.itcl,*.tm,*.irul,*.irule,*.iapp,*.iappimpl,*.impl,*.exp,*.apl,*.test,*.irules,*.expect,*.tmsh,*.tclspec,*.sslictcl set filetype=tcl
```

### Kate

Kate ships with a built-in LSP client. Enable it under **Settings >
Configure Kate > Plugins > LSP Client**, then open **Settings >
Configure Kate > LSP Client > User Server Settings** and paste:

```json
{
  "servers": {
    "tcl": {
      "command": ["/home/you/bin/tcl-lsp-server"],
      "rootIndicationFileNames": ["pkgIndex.tcl", ".git"],
      "highlightingModeRegex": "^Tcl/Tk$",
      "settings": { "tclLsp": { "dialect": "tcl8.6" } }
    }
  }
}
```

### Kakoune

Install [`kak-lsp`](https://github.com/kakoune-lsp/kakoune-lsp),
then in `~/.config/kak-lsp/kak-lsp.toml`:

```toml
[language.tcl]
filetypes = ["tcl"]
roots = ["pkgIndex.tcl", ".git"]
command = "/home/you/bin/tcl-lsp-server"
settings_section = "tclLsp"

[language.tcl.settings.tclLsp]
dialect = "tcl8.6"
```

In `~/.config/kak/kakrc`:

```kak
eval %sh{kak-lsp --kakoune -s $kak_session}
hook global WinSetOption filetype=tcl %{ lsp-enable-window }
```

### Notepad++

1. **Plugins > Plugins Admin…** > install **nppLspClient**.
2. **Plugins > nppLspClient > Edit configuration** and add:

```json
{
  "servers": {
    "tcl": {
      "name": "tcl-lsp",
      "executable": "C:\\Users\\you\\tcl-lsp-server.exe",
      "args": "",
      "fileExtensions": [".tcl", ".tk", ".itcl", ".tm", ".irul", ".irule", ".iapp", ".iappimpl", ".impl", ".exp", ".apl", ".test", ".irules", ".expect", ".tmsh", ".tclspec", ".sslictcl"],
      "initOptions": { "tclLsp": { "dialect": "tcl8.6" } }
    }
  }
}
```

3. Restart Notepad++.

### Geany

Geany 2.0+ bundles `geany-lsp`. Enable it under **Tools > Plugin
Manager > LSP Client**, then edit
`~/.config/geany/plugins/server/lsp.conf`:

```ini
[Tcl]
cmd=/home/you/bin/tcl-lsp-server
use=true
rpc-log=
initialization-options-file=
```

### Lite XL

Install the `lsp` plugin via `lpm install lsp` (or copy from
[lite-xl-plugins](https://github.com/lite-xl/lite-xl-plugins)),
then in `~/.config/lite-xl/init.lua`:

```lua
local lsp = require "plugins.lsp"
lsp.add_server {
  name = "tcl-lsp",
  language = "tcl",
  file_patterns = { "%.tcl$", "%.tk$", "%.itcl$", "%.tm$", "%.irul$", "%.irule$", "%.iapp$", "%.iappimpl$", "%.impl$", "%.exp$", "%.apl$", "%.test$", "%.irules$", "%.expect$", "%.tmsh$", "%.tclspec$", "%.sslictcl$" },
  command = { "/home/you/bin/tcl-lsp-server" },
  settings = { tclLsp = { dialect = "tcl8.6" } },
}
```

### micro

Install [`micro-lsp`](https://github.com/AndCake/micro-plugin-lsp)
via `> plugin install lsp`, then in `~/.config/micro/settings.json`:

```json
{
  "lsp.server": "tcl=/home/you/bin/tcl-lsp-server",
  "lsp.formatOnSave": false
}
```

### CudaText

Install **cuda_lsp** via **Plugins > Addons Manager > Install**,
then create `settings/cuda_lsp/tcl.json` inside the CudaText
settings folder:

```json
{
  "lexers": { "Tcl": "tcl" },
  "cmd_unix": ["/home/you/bin/tcl-lsp-server"],
  "cmd_windows": ["C:\\Users\\you\\tcl-lsp-server.exe"],
  "work_dir": "",
  "tcp_port": 0
}
```

### JupyterLab

```sh
pip install jupyterlab-lsp jupyter-lsp
```

Then in `~/.jupyter/jupyter_server_config.py`:

```python
c.LanguageServerManager.language_servers = {
    "tcl-lsp": {
        "version": 2,
        "argv": ["/home/you/bin/tcl-lsp-server"],
        "languages": ["tcl"],
        "mime_types": ["text/x-tcl", "text/tcl"],
        "display_name": "Tcl LSP",
    },
}
```

Restart JupyterLab. `.tcl` files in the file browser now get
diagnostics, completion, and hover.

### Doom Emacs / Spacemacs

Both ship eglot and lsp-mode. Use the snippets in the [Emacs](#emacs)
section above, dropped into:

- **Doom Emacs:** `~/.doom.d/config.el` (then `doom sync`).
- **Spacemacs:** the `dotspacemacs/user-config` function in `~/.spacemacs`.
