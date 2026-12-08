# KCS: BIGIP6040 — Request read after a local response

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, dataflow

## Profiles

BIG-IP 21.1.0.1 LTM, HTTP/1.1 with HTTP and TCP profiles

## Why

`HTTP::respond 200 content …` and `HTTP::redirect` to a literal absolute
HTTP URL commit the response for the current request. A `return` exits
that handler. A subsequent `HTTP_REQUEST` handler still runs. On the
measured build, `HTTP::path`, `HTTP::uri`, `HTTP::header value X-Probe`, and
`HTTP::header X-Probe` raise an error after commitment. The next request
has its own response state.

The lowest priority number runs first. Equal priorities use the
configured attachment order. The diagnostic is a warning when
every path that reaches the read already has a committed response.
It is a hint when the prior response depends on the request.

## Example

With rule A attached at priority 100 and rule B at priority 900,
the handler in rule B can check whether it has a live HTTP context
before reading a header.

```tcl
when HTTP_REQUEST priority 900 {
    if {[HTTP::has_responded]} {
        return
    }
    set value [HTTP::header X-Probe]
}
```

## Related

- [KCS codes index](README.md)
- [Appliance observations for ordered response handlers](../../design/f5/bigip-appliance-confirmation.md#s1--response-commitment-across-handlers)
- [BIG-IP 21.1.0.1 response commitment follow-up](https://github.com/bitwisecook/tcl-lsp/blob/3083007c59d68874f7b43e0e50b68c11749fbc65/docs/design/f5/bigip-21-follow-up-results.md#state-1--response-commitment-and-cached-headers-across-handlers-slot-3)
- [F5 event priority and assignment order](https://clouddocs.f5.com/api/irules/priority.html)
