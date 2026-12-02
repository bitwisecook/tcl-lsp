# KCS: T101 — Why does the analyser warn about tainted data in an output sink?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, taint

## Profiles

default

## Question

Why does the analyser flag user-controlled data flowing into `puts` or
`tclLog`?

## Why

Unsanitised user input in output commands can inject misleading lines into a
log or a terminal, or forge entries that hide what really happened.

## Symptoms

- A yellow squiggle under the output argument, with the message "Tainted
  variable $name flows into puts; output may contain injected content".
- A **Sanitise $name (strip CR/LF) before output** quick fix on the
  diagnostic.

## Example that triggers it

```tcl
set name [gets stdin]
puts $name
```

The analyser reports **`T101`** on `$name`: the value came from an untrusted
source and reaches `puts`'s content argument.

## Fix

Strip the line-ending characters an attacker would use to forge a record —
this is the edit the quick fix applies:

```tcl
set name [gets stdin]
puts [string map {"\n" "" "\r" ""} $name]
```

The analyser clears the finding for a known fixed numeric or boolean result,
as in `puts "input length: [string length $name]"`. It also recognises a
selected `string map` whose literal mapping proves that both CR and LF are
removed and not reintroduced; the example above is such a mapping. Other text
rewrites, including `regsub` cases without a corresponding proof, remain
attacker-derived for this analysis. If you sanitise the value in a way the
analyser cannot prove, suppress the code at that line.

The injection T101 warns about is a CR or LF that forges a record boundary,
so a value proven free of both clears the diagnostic. The analyser reads that
proof off the mapping you wrote: a `string map` whose keys cover **both**
`"\n"` and `"\r"` and whose replacement values contain neither cannot leave
one behind, whatever it is given. Any other mapping proves nothing, so
`string map {a b}` leaves the warning standing.

Wrapping in place works the same way — `puts [string map {"\n" "" "\r" ""}
$host]` is as good as the two-line form above. A quick fix ("Sanitise $var
(strip CR/LF) before output") writes exactly that wrap.

Commands that guarantee a CR/LF-free result unconditionally clear it too:
`URI::encode`, and any value already known to be an IP address, a port, or an
FQDN. HTML escaping does not: a `string map` that escapes `&`, `<`, `>`, `"`
and `'` leaves CR and LF in place.

## How to suppress

Add `# noqa: T101` on the line **above** the offending command. You can also
turn the code off for a project with `disabled = T101` under `[diagnostics]`
in `.tcl-lsp.ini`, or in your editor with `tclLsp.diagnostics.T101` set to
`false`. See
[how to turn a diagnostic off](../kcs-howto-suppress-diagnostics.md).

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [taint analysis](../../GLOSSARY.md#taint-analysis)
- Related codes: `T100`, `T102`, `IRULE3003`
