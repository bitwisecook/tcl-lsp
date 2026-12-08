# KCS: feature — MCP Server

> **Audience:** User
> **Type:** Functionality

## Summary

Model Context Protocol server exposing analysis/refactoring tools for AI agent integration.

## Applies to

MCP

## Availability

| Context | How |
|---------|-----|
| Claude Desktop | Add to `claude_desktop_config.json` |
| Claude Code / Codex | Registered via the repo `.mcp.json`, which launches `scripts/tcl-mcp` |
| Any MCP client | Run the native `tcl-mcp` binary directly (build with `make rust-mcp`, or let `scripts/tcl-mcp` fetch the prebuilt release asset) |

## How to use

The MCP server defaults to JSON-RPC 2.0 over stdio. The same tools are
available to authenticated clients over Streamable HTTP.

| Tool | Description |
|------|-------------|
| `analyze` | Full analysis: diagnostics (the analyser, the compiler checks, and the source-style pass), symbols, events, event metadata; `disable` / `enable` turn codes off or back on |
| `validate` | Categorised validation report; `disable` / `enable` turn codes off or back on |
| `review` | Security-focused analysis; `disable` / `enable` turn codes off or back on |
| `find-legacy` | Detect legacy patterns eligible for modernisation; `disable` / `enable` turn codes off or back on |
| `optimize` | Optimisation suggestions and rewritten source |
| `unminify_error` | Translate minified Tcl/iRule errors using a symbol map |
| `hover` | Hover information at a position |
| `complete` | Completions at a position |
| `goto_definition` | Find symbol definition |
| `find_references` | Find all symbol references |
| `symbols` | Document symbol hierarchy |
| `code_actions` | Quick fixes for a range |
| `format_source` | Format source code |
| `rename` | Rename a symbol |
| `event_info` | iRules event metadata |
| `command_info` | Command registry lookup |
| `event_order` | Events in firing order |
| `diagram` | Control flow diagram data |
| `call_graph` | Proc call graph |
| `symbol_graph` | Symbol relationship graph |
| `dataflow_graph` | Data-flow and taint graph |
| `xc_translate` | iRule to F5 XC translation |
| `tk_layout` | Tk widget tree extraction |
| `set_dialect` | Set active Tcl dialect |
| `help` | Feature catalogue |

A fresh session uses Tcl 8.6 when the call and source supply no dialect.
Use `set_dialect` to change the session's fallback.

`analyze`, `validate`, `review`, and `find-legacy` also return a
`suppressed` array: every finding the policy hid, with its reason, so an
agent can tell a clean report from one that hid something (see
[how do I turn a diagnostic off?](../kcs-howto-suppress-diagnostics.md)).
These four tools advertise an output schema and return the same JSON in
`structuredContent` and the text content.

The server publishes Tcl and iRules guidance at
`skill://tcl-analysis/SKILL.md`. Read it as a resource or discover it
through the MCP Skills extension.

## Streamable HTTP

Start a loopback listener with a bearer token supplied through an environment
variable. Set the variable in the server's environment before starting it.

```sh
tcl-mcp --http-listen 127.0.0.1:8787 --http-token-env TCL_MCP_TOKEN
```

Point the MCP client at `http://127.0.0.1:8787/mcp` and configure it to send
`Authorization: Bearer <token>` on every request. Use
`--http-token-file /path/to/token` to read the credential from a one-line file
at startup. The server accepts one static token source.

For OAuth, configure the issuer and its JWKS endpoint. JWTs must be signed
with RS256, carry a key ID and subject, match the issuer and audience, and
satisfy all configured scopes. The audience defaults to the public resource
URL. Set `--http-audience` when the issuer uses a distinct audience identifier.
The server loads JWKS before listening and refreshes it every 30 seconds.
A failed refresh suspends JWT authentication until the next successful fetch.
If configured, a static token grants access independently of OAuth.

```sh
tcl-mcp --http-listen 127.0.0.1:8787 \
  --http-resource-url https://mcp.example.com/mcp \
  --http-allowed-host mcp.example.com \
  --http-issuer https://identity.example.com \
  --http-jwks-url https://identity.example.com/jwks \
  --http-scope mcp:tools
```

For a public HTTPS URL, terminate TLS at a reverse proxy and forward the
public Host header to the HTTP listener. Restrict direct access to the
listener. A non-loopback listener requires an explicit HTTPS resource URL.
Clients discover the public resource and issuer at
`/.well-known/oauth-protected-resource/mcp`.

The default Host allowlist accepts `localhost`, `127.0.0.1` and `[::1]`
on any port. The default Origin allowlist accepts HTTP and HTTPS loopback
origins. Repeat `--http-allowed-host` or `--http-allowed-origin` to replace
the corresponding defaults. A Host entry can include a port, and an Origin
entry includes its scheme with an optional port. Native clients can omit
Origin. Clients on session-based protocol revisions keep their own
`set_dialect` preference. On stateless revisions, pass the dialect with
each tool call that needs it.

## Operational context

Native Rust implementation — a single self-contained `tcl-mcp` binary, no runtime dependencies. Uses the same analysis engine (`tcl-compiler`/`tcl-lsp-core`) as the LSP server.

## Failure modes

- Stdin/stdout hijacked by other tools.

## Test anchors

- `rust/tcl-mcp/` crate tests

## Example

An AI agent calls the `analyze` tool over stdio using JSON-RPC 2.0:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/call",
  "params": {
    "name": "analyze",
    "arguments": {
      "source": "when HTTP_REQUEST {\n  log local0. $unset_var\n}\n",
      "dialect": "f5-irules"
    }
  }
}
```

The server responds with a structured report listing the read-before-set
variable diagnostic (`W210`), the single `HTTP_REQUEST` event, and
the full symbol table for the script. The agent can then follow up
with `code_actions` or `optimize` on the same source.

## Discoverability

- [KCS feature index](README.md)
