# estate_preview

[Protocol reference](README.md)

## Input

An object with a required `manifest` and an optional `observed` array.
Each observation contains an `id` and an `observation`. The ID consists
of `authority`, `partition`, `kind`, and `name`. The observation's
`state` is `unknown`, `absent`, `versioned_absent`, or `present`.
`versioned_absent` requires a `revision`. `present` carries `revision`,
`owner` (string or null), `value`, and `restorable`. Supply at most one
observation per ID. Missing observations are unknown.

## Output

Dependency-ordered steps with `id`, `requires`, `activation`, `action`,
and `reason`. An action is `create`, `update`, `already_satisfied`,
or `blocked`. Reasons are strings or null.

## Example

From the repository root, wrap the [estate input fixture](../../../../docs/design/f5/examples/checkout-estate.json).

```sh
jq '{version:1, operation:"estate_preview", input:.}'   docs/design/f5/examples/checkout-estate.json |
  f5-query binding | jq '.result[] | {id, action, reason}'
```
