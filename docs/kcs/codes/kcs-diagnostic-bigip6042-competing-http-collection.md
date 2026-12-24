# KCS: BIGIP6042 — competing HTTP request collection

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, dataflow

## Why

On BIG-IP 21.1.0.1 with the built-in TCP and HTTP profiles, an
`HTTP::collect 2` call raises `ERR_ARG` if an earlier attached
`HTTP_REQUEST` handler still has an `HTTP::collect 4` pending. A caught error
leaves the four-byte collection active. An uncaught error resets the request.

The diagnostic highlights the later collector and identifies the rule and
line of the earlier collector. Priorities determine handler order.
Attachment order breaks ties. The check covers the measured two- and
four-byte conflict and the caught three- and four-byte requests while a
four-byte collection is pending. The follow-up measured `ERR_ARG` and
retention of the original collection in both caught cases.

Coordinate collection across the attached rules so the first handler
requests the intended threshold. A later handler can inspect the same
payload in `HTTP_REQUEST_DATA`.

## Related

- [KCS codes index](README.md)
- [BIG-IP appliance collection measurements](../../design/f5/bigip-appliance-confirmation.md#s3--competing-collectors)
- [BIG-IP 21 follow-up collection measurements](https://github.com/bitwisecook/tcl-lsp/blob/3083007c59d68874f7b43e0e50b68c11749fbc65/docs/design/f5/bigip-21-follow-up-results.md#state-2--http-collection-thresholds-and-generations-slot-3)
