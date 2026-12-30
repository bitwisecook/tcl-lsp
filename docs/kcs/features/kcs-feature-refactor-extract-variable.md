# KCS: feature — Refactor: Extract Variable

> **Audience:** User
> **Type:** Functionality

## Summary

Extract a selected expression into a named variable, replacing the selection with `$var`.

## Applies to

all-editors, MCP, Claude skill, refactoring

## How to use

### Editor (all editors via LSP)

Select an expression in your code and trigger code actions (Ctrl+. in VS Code, `<leader>ca` in Neovim). Choose **"Extract into variable '$result'"** from the lightbulb menu.

### MCP

Call the `extract_variable` tool with `source`, `start_line`, `start_character`, `end_line`, `end_character`, and optionally `var_name` (default `result`).

### Claude Code

The `/tcl-refactor` skill calls the `refactor` tool, which lists extract-variable when a selection is available.

## Before / After

### Before

```tcl
proc greet {name} {
    puts "Hello [string totitle $name]!"
}
```

### After

```tcl
proc greet {name} {
    set result [string totitle $name]
    puts "Hello $result!"
}
```

The `[string totitle $name]` expression is extracted into `$result`, and the original site is replaced with the variable reference. The MCP tool takes an optional `var_name`; the editor code action uses `result`. When that name already appears anywhere in the file, the refactoring picks the first unused `result_2`, `result_3`, … instead, so an existing variable is never overwritten. A namespace-qualified name that already appears is declined.

## Operational context

The refactoring inserts a `set var expr` line before the command that contains the selection, inside the body or `switch` clause that runs it, then replaces the selected span with `$var`. Edits are applied bottom-to-top by offset so the insertion does not shift the replacement position.

## Failure modes

- Extracting an expression with side effects changes evaluation order.
- Selection spans multiple statements (returns `None`).
- Empty or whitespace-only selection (returns `None`).

## Samples

- `25-extract-variable-before.tcl` — before extraction
- `25-extract-variable-after.tcl` — after extraction

## Discoverability

- [KCS feature index](README.md)
- [Refactoring tools overview](kcs-feature-refactorings.md)
