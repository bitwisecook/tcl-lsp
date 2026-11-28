# Which undocumented pseudo-header names does `HTTP::header` accept over HTTP/1 (the owner's recalled `:S`), and what do they do?

- **Status:** answered on 21.1
- **Asked by:** the owner, 2026-11-28 (recollection that `HTTP::header :S` exists for HTTP/1 and is undocumented)
- **Waiting on it:** the registry's `HTTP::header` name argument; the simulator's HTTP start-line model
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The editor schema and man pages do not mention pseudo-header names. If F5 accepts them, the LSP must not flag them and should model their effect on the start line.

## What is needed

Every candidate `:X` name through each `HTTP::header` subcommand, in request and response, over HTTP/1.0 and 1.1, with the effect on the wire.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, HTTP/1.1 and 1.0 | `HTTP::header replace` accepts `:M` (method) and `:U` (URI) in requests and `:S` (status) in responses, and `:V` with an `HTTP/1.x` value in requests (TMM then adds `Connection`; `HTTP::version` is unchanged). `:S` in a request, `:M`/`:U` in a response and `:R` give `ERR_NOT_SUPPORTED`; a bare `1.0` for `:V` gives `ERR_ARG`. `value`, `values`, `exists`, `count` and `names` never see them, for any single-letter name. | [http-header-pseudo-req-M](../../tcl/bigip-bq-http-header-pseudo-req-M.md) · [http-header-pseudo-req-U](../../tcl/bigip-bq-http-header-pseudo-req-U.md) · [http-header-pseudo-req-V-http](../../tcl/bigip-bq-http-header-pseudo-req-V-http.md) · [http-header-pseudo-resp-S](../../tcl/bigip-bq-http-header-pseudo-resp-S.md) · [http-header-pseudo-resp-R](../../tcl/bigip-bq-http-header-pseudo-resp-R.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `HTTP::header value -all :S` adds a header literally named `-all` to the message. | [http-header-pseudo-dash-all](../../tcl/bigip-bq-http-header-pseudo-dash-all.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM and wire | Not an option: two arguments make `value` the setter. `value -all :S` sends `-all: :S`, `value -all Host` sends `-all: Host`, `value -foo bar` sends `-foo: bar`, and the bare `HTTP::header -all :S` does the same; a one-argument read of an absent header inserts nothing. The loader accepts all of these; it refuses `values -all Host` (`unexpected token(s)`). | [http-header-dash-all-value-dash-all-S](../../tcl/bigip-bq-http-header-dash-all-value-dash-all-S.md) · [http-header-dash-all-value-dash-foo-bar](../../tcl/bigip-bq-http-header-dash-all-value-dash-foo-bar.md) · [http-header-dash-all-value-absent-read](../../tcl/bigip-bq-http-header-dash-all-value-absent-read.md) |

All evidence files for this question:

- [http-header-dash-all-bare-dash-all-S](../../tcl/bigip-bq-http-header-dash-all-bare-dash-all-S.md)
- [http-header-dash-all-value-absent-read](../../tcl/bigip-bq-http-header-dash-all-value-absent-read.md)
- [http-header-dash-all-value-dash-all-Host](../../tcl/bigip-bq-http-header-dash-all-value-dash-all-Host.md)
- [http-header-dash-all-value-dash-all-S](../../tcl/bigip-bq-http-header-dash-all-value-dash-all-S.md)
- [http-header-dash-all-value-dash-foo-bar](../../tcl/bigip-bq-http-header-dash-all-value-dash-foo-bar.md)
- [http-header-pseudo-colon-1](../../tcl/bigip-bq-http-header-pseudo-colon-1.md)
- [http-header-pseudo-colon-2](../../tcl/bigip-bq-http-header-pseudo-colon-2.md)
- [http-header-pseudo-colon-3](../../tcl/bigip-bq-http-header-pseudo-colon-3.md)
- [http-header-pseudo-dash-all](../../tcl/bigip-bq-http-header-pseudo-dash-all.md)
- [http-header-pseudo-req-M](../../tcl/bigip-bq-http-header-pseudo-req-M.md)
- [http-header-pseudo-req-U](../../tcl/bigip-bq-http-header-pseudo-req-U.md)
- [http-header-pseudo-req-V](../../tcl/bigip-bq-http-header-pseudo-req-V.md)
- [http-header-pseudo-req-V-http](../../tcl/bigip-bq-http-header-pseudo-req-V-http.md)
- [http-header-pseudo-resp-R](../../tcl/bigip-bq-http-header-pseudo-resp-R.md)
- [http-header-pseudo-resp-S](../../tcl/bigip-bq-http-header-pseudo-resp-S.md)
- [http-header-pseudo-resp-V](../../tcl/bigip-bq-http-header-pseudo-resp-V.md)

## What the answers mean

The pseudo-names are write-only start-line setters: `HTTP::header replace :M`, `:U`, `:V` on requests and `:S` on responses. The registry should accept them for `replace` only, per side, and the simulator should apply them to the start line. `value -all` is not an option: with two arguments `value` is the setter, which the registry already models (`HEADER_SETTER`, arity 2); a stale installed LSP build reported E003 for it, and the current source does not (`fp_sty_hdr_*` tests).

## Still open

`insert` and `remove` with pseudo-names, and HTTP/2, were not tested.
