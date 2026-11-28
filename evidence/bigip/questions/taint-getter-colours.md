# Do the sanitisers and fixed-shape getters the taint checks trust produce the claimed shapes?

- **Status:** partly answered
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 16
- **Waiting on it:** IRULE3001–IRULE3004, IRULE3101, T106 (`classify_substitution_taint` in `rust/tcl-compiler/src/taint.rs`); the registry rows in `rust/tcl-registry/src/commands/irules/`
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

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

All evidence files for this question:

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

`PATH_PREFIXED` must stop clearing IRULE3004: `HTTP::uri` is not always path-prefixed and a leading `//` gives a protocol-relative redirect. `HTML::encode` must not be trusted as a sanitiser because it does not exist on 21.1.

## Still open

`SSL::sni` with control bytes; an IPv6 client with a route domain; other releases.
