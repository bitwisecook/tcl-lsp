# KCS: IRULE1001 — Why does the analyser flag a command as invalid in this event?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Question

Why does the analyser report that a command is not valid in this event context?

## Why

A command only works in events that give it the data and the connection state it needs. Called elsewhere it returns nothing useful, or raises an error.

## Symptoms

- A yellow squiggle appears under the command. The message names the event and
  the reason: "'HTTP::respond' may not work in RULE_INIT: transport is none,
  needs tcp; requires profile FASTHTTP or HTTP." A command with a closed set of
  legal events reads "'…' cannot be used in RULE_INIT. Available in: …"
  instead.

## Example that triggers it

```tcl
when RULE_INIT {
  HTTP::respond 200
}
```

The analyser reports **`IRULE1001`** on `HTTP::respond`. `RULE_INIT` runs
during rule initialisation, before there is an HTTP connection.

On BIG-IP 21.1.0.1 build 0.0.26, `RULE_INIT` ran on all four TMMs when the
unattached lab rule loaded. The tested HTTP calls loaded with warnings and
failed on evaluation. The tested `TCP::collect 4` and `TCP::payload` calls
loaded without warnings and failed on evaluation. With an explicit
21.1.0.1 target, the diagnostic reports both outcomes for the measured forms.

For a `gtm rule` on that release, the diagnostic also identifies a
`DNS::question name` call in `LB_SELECTED`. The measured rule loaded and the
call failed during evaluation. `DNS::rrname` returned the query name in the
same event. [GTM appliance observations](https://github.com/bitwisecook/tcl-lsp/blob/bigip-21-analysis-probes/docs/design/f5/bigip-21-follow-up-results.md#scope-1-addendum--gtm-vocabulary-on-a-real-gtm-listener-slot-1)

## Fix

Move the command to an event that carries the connection it needs:

```tcl
when HTTP_REQUEST {
  HTTP::respond 200
}
```

## How to suppress

Add `# noqa: IRULE1001` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [STATE-7 appliance observations](https://github.com/bitwisecook/tcl-lsp/blob/3083007c59d68874f7b43e0e50b68c11749fbc65/docs/design/f5/bigip-21-follow-up-results.md#state-7--rule_init-execution-vs-rule-loading)
- Related codes: `IRULE1002`, `IRULE1003`
