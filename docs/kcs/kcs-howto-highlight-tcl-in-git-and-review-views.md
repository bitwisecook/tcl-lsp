# KCS: How do I get Tcl highlighting in Git history and merge-request views?

> **Audience:** User
> **Type:** How-To

## Applies to

VS Code, Neovim 0.11+, semantic highlighting, navigation

## Question

How do I get full Tcl highlighting when I open a `.tcl` file from the
**Source Control** graph, an older Git revision, or a review plugin?

## Before you start

- In VS Code, check the URI scheme your extension uses. Built-in Git uses
  `git`. GitLab Workflow uses `gl-review` for merge-request diffs and
  `gitlab-remote` for remote files.
- In Neovim, configure the [native Tcl language client](../../editors/neovim/README.md#neovim-011-native-lsp).

## Answer

### VS Code

The desktop client attaches to workspace files (`file`), unsaved files
(`untitled`), and Git revisions (`git`) by default. Add other review schemes
to `tclLsp.viewOnlySchemes`.

```json
"tclLsp.viewOnlySchemes": ["git", "gl-review", "gitlab-remote"]
```

Reload the window when VS Code asks; the list is read when the language
client starts.

The client treats files on these schemes as read-only review views.

- They get semantic highlighting and hover.
- They get no diagnostics, so an old revision never fills the
  **Problems** panel.
- Definition, references, rename, and call and type hierarchy skip other
  review views. Requests from an open review can still return locations in
  that review. Workspace symbols exclude all review views.
- Their procs never count for your workspace files. An old revision that
  still defines a deleted proc, or an older signature, does not hide an
  argument-count or unknown-command warning in the working tree.

The list excludes `file` and `untitled`. Remove `git` from the list to go
back to plain TextMate colouring for Git revisions.

### Neovim

Enable the [review client](../../editors/neovim/README.md#git-revisions-and-review-buffers)
for semantic highlighting and hover in Fugitive and Diffview. Its separate
language server keeps historical buffers out of workspace navigation and
diagnostics.

## How to tell it worked

In VS Code, open an older revision of a `.tcl` file from the **Source
Control** graph. Procedure names and variables are coloured like in the
working file. **Find All References** on a proc in the working file lists
only workspace locations. [Before and after screenshots](https://github.com/bitwisecook/tcl-lsp/pull/2550#screenshots)

In Neovim, run `:Gedit HEAD:%` from a Tcl file with Fugitive loaded. Use
`K` on a Tcl command in the revision to open the language server's hover.
[Neovim screenshot](../screenshots/neovim-git-review.png)

## Related

- [KCS index](README.md)
- [How do I hide Tcl diagnostics in diff and compare views?](kcs-howto-hide-diagnostics-in-diff-views.md)
- [Glossary](../GLOSSARY.md)
