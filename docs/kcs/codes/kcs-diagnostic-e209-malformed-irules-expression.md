# KCS: E209 — malformed literal iRules expression

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

F5 iRules

## Why

The syntax of an expression written in the iRule is incomplete or invalid.
The diagnostic points to the offending token, including inside a command
substitution. For an operator missing its final operand, it points to the
operator. W003 covers operators the active dialect does not support.

## Example

```tcl
when RULE_INIT {
    set static::result [expr {1 +}]
}
```

Add the missing operand after `+` or remove the operator if the expression
should return `1`.

## Related

- [KCS codes index](README.md)
- [Diagnostics](../features/kcs-feature-diagnostics.md)
