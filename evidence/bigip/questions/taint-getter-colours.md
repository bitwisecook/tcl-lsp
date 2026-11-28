# Do the sanitisers and fixed-shape getters the taint checks trust produce the claimed shapes?

- **Status:** answered on 21.1 (IPv6 route-domain client unavailable on a single-NIC unit)
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 16
- **Waiting on it:** IRULE3001–IRULE3004, IRULE3101, T106 (`classify_substitution_taint` in `rust/tcl-compiler/src/taint.rs`); the registry rows in `rust/tcl-registry/src/commands/irules/`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The diagnostics stay silent for values from sanitisers or `PATH_PREFIXED`/`IP_ADDRESS`/`PORT` getters; none is measured.

## What is needed

The item's requests and logged values.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `HTML::encode`, `URI::encode_component` and `URI::escape` do not exist (`invalid command name`; literal `HTML::encode` is refused at load). `URI::encode` percent-encodes CR, LF, `<`, `>`, `"`, `&`, `=`, `%` but leaves `'`. `HTTP::uri` is `http://h/x` for an absolute-form request and `*` for `*`. `//evil.example/x` and `/\evil.example/x` pass through `HTTP::uri` and `HTTP::path`; `-normalized` gives `/evil.example/x`. `HTTP::redirect [HTTP::uri]` then sends `Location: //evil.example/x` and `Location: /\evil.example/x`. `IP::client_addr` and `TCP::client_port` were plain. | [item16-taint-colours](../../tcl/bigip-bq-item16-taint-colours.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `SSL::sni name` in `CLIENTSSL_CLIENTHELLO` returned empty for every server name, including `www.example.com`; `SSL::extensions -type 0` returned the raw server_name extension with `a b\r\nc` and `a\0b` byte for byte. | [item16-ssl-sni-control-bytes](../../tcl/bigip-bq-item16-ssl-sni-control-bytes.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | An IPv6 client: `IP::client_addr` and `IP::remote_addr` are the bare literal `fd5b:6e63::80` (no brackets, zone or `%`), `TCP::client_port` digits. Route-domain clients were not available on the single-VLAN VE. | [item16-ipv6-client-addr](../../tcl/bigip-bq-item16-ipv6-client-addr.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic (route domain 99 on a tagged VLAN) | An IPv4 client in route domain 99: `IP::client_addr` and `IP::remote_addr` are `10.99.0.80%99` and `IP::local_addr` `10.99.0.24%99` (the `%id` suffix is part of the value); `ROUTE::domain` is 99. The IPv6 client could not be reached on this single-NIC unit. | [item16-route-domain-client-addr](../../tcl/bigip-bq-item16-route-domain-client-addr.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `SSL::sni name` stays empty in `CLIENTSSL_CLIENTHELLO`, `CLIENTSSL_HANDSHAKE` and `HTTP_REQUEST` after a completed handshake with a server name; with a client-SSL profile that sets `server-name configured.example` it returns `configured.example` whatever the client sent. It reports configuration, not client input. | [item16-ssl-sni-name-after-handshake](../../tcl/bigip-bq-item16-ssl-sni-name-after-handshake.md) · [item16-ssl-sni-name-configured-server-name](../../tcl/bigip-bq-item16-ssl-sni-name-configured-server-name.md) |

All evidence files for this question:

- [item16-ipv6-client-addr](../../tcl/bigip-bq-item16-ipv6-client-addr.md)
- [item16-route-domain-client-addr](../../tcl/bigip-bq-item16-route-domain-client-addr.md)
- [item16-ssl-sni-control-bytes](../../tcl/bigip-bq-item16-ssl-sni-control-bytes.md)
- [item16-ssl-sni-name-after-handshake](../../tcl/bigip-bq-item16-ssl-sni-name-after-handshake.md)
- [item16-ssl-sni-name-configured-server-name](../../tcl/bigip-bq-item16-ssl-sni-name-configured-server-name.md)
- [item16-taint-colours](../../tcl/bigip-bq-item16-taint-colours.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 16:

```markdown
16. **Sanitisers and getter colours the taint diagnostics trust.** Not a
    naming question. In a `when` handler the taint diagnostics (IRULE3001 to
    IRULE3004, IRULE3101, T106) stay silent when a value went through a
    command the registry marks as a sanitiser, or came from a getter whose
    result has a fixed shape (`classify_substitution_taint`,
    `rust/tcl-compiler/src/taint.rs`; the rows are in
    `rust/tcl-registry/src/commands/irules/`). None of these claims is
    measured. Run in `when HTTP_REQUEST` against a request for
    `/a%0d%0aX:%20y?q=<b>"&'%0d%0a` with the header
    `X-T: <script>"&'` and log each result with `binary scan $v H* hex`
    so control characters show:
    - `HTML::encode [HTTP::header value X-T]`: the registry claims no `<`,
      `>`, `"`, `&` and no CR or LF remain (`HTML_ESCAPED`, `CRLF_FREE`).
      Say also whether `HTML::encode` exists on the build at all.
    - `URI::encode [HTTP::query]`, `URI::encode_component [HTTP::query]` and
      `URI::escape [HTTP::query]`: claimed percent-encoded with no CR or LF
      (`URL_ENCODED`, `CRLF_FREE`).
    - `HTTP::uri` and `HTTP::path`, bare and with `-normalized`: claimed
      always to begin with `/` (`PATH_PREFIXED`). Send also a request line with an absolute URI
      (`GET http://h/x HTTP/1.1`) and one with `*` (`OPTIONS *`).
      IRULE3004 treats `PATH_PREFIXED` as a same-origin redirect target, so
      `HTTP::redirect [HTTP::uri]` is silent. Send also
      `GET //evil.example/x HTTP/1.1` and `GET /\evil.example/x HTTP/1.1`,
      log `[HTTP::uri]`, `[HTTP::path]` and `[HTTP::path -normalized]`, and
      run `HTTP::redirect [HTTP::uri]` with the response's `Location`
      captured. If TMM passes a leading `//` or `/\` through, the value is a
      protocol-relative redirect to another host and `PATH_PREFIXED` must
      stop clearing IRULE3004.
    - `IP::client_addr`, `IP::remote_addr`: claimed an address literal only
      (`IP_ADDRESS`); include an IPv6 client with a route domain (`%1`).
    - `TCP::client_port`, `TCP::remote_port`: claimed decimal digits only
      (`PORT`).
    - `SSL::sni` (in `CLIENTSSL_CLIENTHELLO`, with a client that sends the
      server name `a b\r\nc`): claimed a DNS name with no whitespace or
      control characters (`FQDN`). If TMM passes the bytes through, the
      colour has to go.
```


## What the answers mean

`PATH_PREFIXED` must stop clearing IRULE3004: `HTTP::uri` is not always path-prefixed and a leading `//` gives a protocol-relative redirect. `HTML::encode` must not be trusted as a sanitiser because it does not exist on 21.1. Anything that derives the server name from `SSL::extensions` carries control bytes, so a `FQDN` colour there is wrong. `IP_ADDRESS` must allow a `%id` route-domain suffix.

## Still open

An IPv6 client in a non-default route domain: a single-NIC VE cannot hold a self IP in that route domain, so neighbour discovery for the virtual address is unanswered; it needs a multi-NIC unit.
