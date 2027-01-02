# KCS: How do I install tcl-lsp with Nix?

> **Audience:** User
> **Type:** How-To

## Applies to

tcl-lsp CLI, VS Code, Neovim, Helix, Emacs, MCP

## Question

How do I install the `tcl` command, the language server, and the VS Code
extension on NixOS, or with Nix on another system?

## Before you start

- Nix with the `nix-command` and `flakes` features enabled.
- x86-64 or arm64 Linux, or a Mac with Apple silicon. Only x86-64 Linux has been
  built so far; the other two are set up in the flake but untested.
- Time for the first build. There is no binary cache, so Nix compiles the
  programs on your machine.
- More than 16 GB of memory. With less, add `--max-jobs 1` to the commands below,
  so that Nix compiles one program at a time.

## Answer

### Try it without installing

```sh
nix run github:bitwisecook/tcl-lsp -- lint src
```

### Install the programs

This installs `tcl`, `tcl-lsp-server`, and `tcl-mcp`:

```sh
nix profile add github:bitwisecook/tcl-lsp
```

To install only one of them, name it: `github:bitwisecook/tcl-lsp#tcl`,
`#tcl-lsp-server`, or `#tcl-mcp`. To choose a release, add its tag after the
repository, such as `github:bitwisecook/tcl-lsp/vX.Y.Z#tcl`.

Neovim, Helix, and Emacs then find `tcl-lsp-server` on your `PATH`. Configure
them as [the editor guide](../../INSTALL-editors.md) shows.

### Use it in a NixOS or Home Manager flake

Add the input:

```nix
inputs.tcl-lsp.url = "github:bitwisecook/tcl-lsp";
```

Then add the packages, here with Home Manager:

```nix
{ inputs, pkgs, ... }:
let
  tcl-lsp = inputs.tcl-lsp.packages.${pkgs.stdenv.hostPlatform.system};
in
{
  home.packages = [ tcl-lsp.default ];
  programs.vscode = {
    enable = true;
    profiles.default.extensions = [ tcl-lsp.vscode-extension ];
  };
}
```

On NixOS, put `tcl-lsp.default` in `environment.systemPackages`.

Don't make the flake's `nixpkgs` input follow your own. The build needs the Rust
and `wasm-bindgen` versions that its lock file names.

## How to tell it worked

```sh
tcl --version
```

The command prints the version and the commit it was built from. In VS Code, open a
`.tcl` file. Warnings appear as you type.

## Related

- [KCS index](README.md)
- [Glossary](../GLOSSARY.md)
- [CLI installation](../../INSTALL-cli.md)
- [Editor installation](../../INSTALL-editors.md)
- [How to lint in a container](kcs-howto-lint-in-a-container.md)
