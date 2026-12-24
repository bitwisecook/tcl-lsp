# KCS: IRULE2005 — Why does the analyser link an iRules command to an F5 advisory?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Question

Why does the analyser say that a command is covered by an F5 security advisory?

## Why

F5 published an advisory that names the command. The analyser reports these forms:

| Command | Article | CVE |
|---|---|---|
| `PSC::ip_address` | K000163939 | CVE-2026-120285 |
| `MR::message route` | K000163940 | CVE-2026-120292 |
| `GENERICMESSAGE::route` | K000163941 | CVE-2026-116953 |
| `DNS::scrape` | K000163945 | CVE-2026-120722 |
| `PEM::subscriber` | K000163946 | CVE-2026-121805 |

The severity depends on the BIG-IP release you target:

| Target release | Result |
|---|---|
| In an affected range, such as `21.1.0.1` | Warning |
| A full build number F5 lists as fixed, such as `21.1.0.4.0.19.3` | No finding |
| Any other release, or none set | Information |

`21.1.0.4` alone stays at information, because it does not say which
engineering fix is installed. The finding never claims that your rule can be
exploited.

## Symptoms

- A mark appears on the command, or on `route` in `MR::message route`, with the
  message "'MR::message route' is covered by F5 K000163940 (CVE-2026-120292).
  Check the installed BIG-IP build and configuration."
- Editors that support links on codes open the F5 article from `IRULE2005`.

## Example that triggers it

```tcl
when MR_INGRESS { MR::message route }
```

## Fix

1. Open the article and check whether your configuration meets its conditions.
2. Compare the build that `tmsh show sys version` prints with the fixed builds.
3. Set `tclLsp.bigipVersion` to the full build number. The finding goes away
   when F5 lists that build as fixed.

## How to suppress

Add `# noqa: IRULE2005` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- Related codes: `IRULE2003`
