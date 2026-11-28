# TS-09: do the quick-fix texts' claims hold?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 27
- **Waiting on it:** server `irules::{irule3001_*, irule3002_wrap_uri_encode, irule3004_no_autofix, t101_*, t102_*, t103_*, t106_*}`, `tcl-mcp` `review_reports_the_compiler_check_families`
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Unencoded `HTTP::host` is echoed raw into HTML and into a redirect; an HTML-encoding proc and `URI::encode` neutralise it; a CRLF in a header value splits it (`X-Injected: b` arrives as its own header); `static::` written in `HTTP_REQUEST` counts per TMM (1, 2 on each of four TMMs). | [ts09-quickfix-claims](../../tcl/bigip-bq-ts09-quickfix-claims.md) |

All evidence files for this question:

- [ts09-quickfix-claims](../../tcl/bigip-bq-ts09-quickfix-claims.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 27:

```markdown
27. **TS-09, the quick-fix claims.** Tests: server `irules::{irule3001_*, irule3002_wrap_uri_encode, irule3004_no_autofix, t101_*, t102_*, t103_*, t106_*}`, `tcl-mcp` `review_reports_the_compiler_check_families`. With `Host: "><b>x` log the response body of `HTTP::respond 200 content "<h1>[HTTP::host]</h1>"` and of the same with an HTML-encoding proc; a redirect with `HTTP::redirect "http://x/[HTTP::uri]"` against `[URI::encode [HTTP::uri]]`; `HTTP::header insert X "a\r\nb"` against the same with CRLF stripped; `regexp [HTTP::uri]` against a quoted pattern; `set static::debug 0` in `RULE_INIT` against `HTTP_REQUEST`. Confirms: the unencoded forms echo the raw value and the encoded forms do not, a CRLF in a header value splits the header, and a `static::` write outside `RULE_INIT` is visible per TMM only, each as the fix text claims.
```


## What the answers mean

`HTML::encode` does not exist on 21.1, so a fix text that suggests it is wrong for this release.

## Still open

Other releases.
