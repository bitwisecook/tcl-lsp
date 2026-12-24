# KCS: IRULE2201 — iRule source size limit

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, lexing

## Profiles

F5 iRules

## Why

The source buffer exceeds 65,520 UTF-8 bytes. The highlight marks the character
containing the first byte beyond that threshold, including when a multibyte
character crosses it. On BIG-IP VE 21.1.0.1, the measured maximum stored
definition was 65,520 bytes. Merge and REST normalise whitespace,
`tmsh create` reserialises the rule, and the GUI transports non-ASCII
as entities. The warning measures the source before those transformations.
Reduce the source or split the logic into smaller rules while preserving
their event ordering. [F5 K9204](https://my.f5.com/manage/s/article/K9204)

## Related

- [KCS codes index](README.md)
- [BIG-IP 21 LOAD-1 results](https://github.com/bitwisecook/tcl-lsp/blob/3083007c59d68874f7b43e0e50b68c11749fbc65/docs/design/f5/bigip-21-follow-up-results.md#load-1-rule-source-size-limit-and-unicode-storage)
