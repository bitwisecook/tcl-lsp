# KCS: feature — Refactor: switch to dict lookup

> **Audience:** User
> **Type:** Functionality

## Summary

Convert a `switch -exact` where every arm sets the same variable (or returns a value) into a `dict create` + `dict get`.

## Applies to

all-editors, MCP, Claude skill, refactoring

## How to use

### Editor (all editors via LSP)

Place the cursor on a `switch -exact` command where every arm follows `set var value` or `return value`. Trigger code actions and choose **"Convert to dict lookup on '<var>'"** (**"Convert to dict lookup"** when the arms return).

### MCP

Call the `switch_to_dict` tool with `source`, `line`, and `character`.

### Claude Code

The `/tcl-refactor` skill calls the `refactor` tool, which lists switch-to-dict when the cursor is on an eligible `switch`.

## Before / After

### Before

```tcl
proc get_color {level} {
    switch -exact -- $level {
        "error"   { set color red }
        "warning" { set color yellow }
        "info"    { set color blue }
        "debug"   { set color grey }
    }
    return $color
}
```

### After

```tcl
proc get_color {level} {
    set color_key $level
    set color_map [dict create error red warning yellow info blue debug grey]
    if {[dict exists $color_map $color_key]} {
        set color [dict get $color_map $color_key]
    }
    return $color
}
```

The switch is replaced with a dict that maps keys to values, and the lookup runs only when the dict has the key. A `switch` that no arm matches does nothing, so an unguarded `dict get` would raise an error instead.

## Operational context

The refactoring detects two body patterns: `set var value` (all arms set the same variable) and `return value` (all arms return). Only `-exact` mode switches are supported. The subject is stored first, so it is evaluated once. A `default` arm becomes the `else` branch. Requires at least 2 arms.

## Failure modes

- Switch uses `-glob` or `-regexp` mode (returns `None`).
- Arms have mixed body shapes (some `set`, some `return`) (returns `None`).
- Fewer than 2 arms (returns `None`).
- An arm value contains `$` or `[…]`: `dict create` would evaluate it even when its arm is not chosen (returns `None`).
- Two arms have the same pattern, or `<var>_key` or `<var>_map` already appears in the file (returns `None`).
- `dict` does not exist in the selected Tcl version, or the file defines a command named `set`, `dict`, `if` or `return` (returns `None`).

## Samples

- `28-switch-to-dict-before.tcl` — before conversion
- `28-switch-to-dict-after.tcl` — after conversion

## Discoverability

- [KCS feature index](README.md)
- [Refactoring tools overview](kcs-feature-refactorings.md)
