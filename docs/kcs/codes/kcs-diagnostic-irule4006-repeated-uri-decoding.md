# KCS: IRULE4006 — Why does the analyser flag a repeated URI decode?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, ssa

## Profiles

default, dialect:irule

## Question

Why does the analyser flag a second `URI::decode` in a per-request handler?

## Why

Two assignments decode the same local value with the same command.
The handler can reuse the first decoded value. [F5 URI::decode](https://clouddocs.f5.com/api/irules/URI__decode.html)

## Example that triggers it

```tcl
when HTTP_REQUEST {
    set encoded [HTTP::header value X-Encoded-Label]
    set label [URI::decode $encoded]
    set logged_label [URI::decode $encoded]
}
```

The hint highlights the second `URI::decode`. In this example,
`set logged_label $label` reuses the existing result.

## Limits

The analyser requires both decodes to be in the same executable block with
the same reaching definition for the input. They can be adjacent or separated
by literal assignments to unrelated, unobservable scalars. The hint requires
the first decoded value to still be available.

## How to suppress

Add `# noqa: IRULE4006` above the second assignment.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
