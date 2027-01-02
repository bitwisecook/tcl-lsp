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

| Tool | Description | Arguments |
|------|-------------|-----------|
| `index_status` | Saved Tcl workspace and library indexes and their sizes (native builds only) |  |
| `call_graph` | Proc call graph with call sites, roots, and leaves | `source`*, `dialect` |
| `symbol_graph` | Scope, definition, and reference graph | `source`*, `dialect` |
| `dataflow_graph` | Data-flow and taint graph | `source`*, `dialect` |
| `def_use_chains` | SSA def-use chains and memory-SSA aliases, optionally for one variable | `source`*, `dialect`, `variable` |
| `memory_aliases` | Memory-SSA alias sets (`upvar`/`global`/`variable`) with reasons | `source`*, `dialect` |
| `diagram` | Control flow diagram data | `source`*, `dialect` |
| `detect_dialect` | Detect the dialect from source and an optional file name | `source`*, `filename` |
| `event_order` | Events in firing order | `source`* |
| `format_source` | Format source code | `source`*, `dialect`, `indent_size`, `indent_style`, `max_line_length`, `options` |
| `optimize` | Optimisation suggestions and rewritten source | `source`*, `dialect`, `profile`, `disable`, `enable` |
| `compile_wasm` | Compile source to a WebAssembly module | `source`*, `dialect` |
| `inline_variable` | Inline a single-use variable | `source`*, `line`*, `character`*, `dialect` |
| `if_to_switch` | Convert an if/elseif chain on one variable to `switch` | `source`*, `line`*, `character`*, `dialect` |
| `switch_to_dict` | Convert a `switch` whose arms set one variable to a dict lookup | `source`*, `line`*, `character`*, `dialect` |
| `brace_expr` | Brace an unbraced `expr` argument | `source`*, `line`*, `character`*, `dialect` |
| `analyze` | Full analysis: diagnostics (the analyser, the compiler checks, and the source-style pass), symbols, events, event metadata; `disable` / `enable` turn codes off or back on | `source`*, `dialect`, `disable`, `enable` |
| `validate` | Categorised validation report; `disable` / `enable` turn codes off or back on | `source`*, `dialect`, `disable`, `enable` |
| `review` | Security-focused analysis; `disable` / `enable` turn codes off or back on | `source`*, `dialect`, `disable`, `enable` |
| `find-legacy` | Detect legacy patterns eligible for modernisation; `disable` / `enable` turn codes off or back on | `source`*, `dialect`, `disable`, `enable` |
| `event_info` | iRules event metadata | `event_name`* |
| `command_info` | Command registry lookup | `command_name`*, `bigip_version` |
| `symbols` | Document symbol hierarchy | `source`*, `dialect` |
| `hover` | Hover information at a position | `source`*, `line`*, `character`*, `dialect` |
| `complete` | Completions at a position | `source`*, `line`*, `character`*, `dialect` |
| `goto_definition` | Find symbol definition | `source`*, `line`*, `character`*, `dialect` |
| `find_references` | Find all symbol references | `source`*, `line`*, `character`*, `dialect` |
| `rename` | Rename a symbol | `source`*, `line`*, `character`*, `new_name`*, `dialect` |
| `code_actions` | Quick fixes for a range | `source`*, `start_line`*, `start_character`*, `end_line`*, `end_character`*, `dialect`, `disable`, `enable` |
| `extract_variable` | Extract a selected expression into a `set` binding | `source`*, `start_line`*, `start_character`*, `end_line`*, `end_character`*, `var_name` |
| `extract_datagroup` | Extract an if/switch over literals into an iRules data-group lookup | `source`*, `line`*, `character`*, `dg_name` |
| `refactor` | List the refactorings available at a selection | `source`*, `start_line`*, `start_character`*, `end_line`*, `end_character`*, `dialect` |
| `generate_docstring` | Generate a docstring stub for a named proc | `source`*, `proc_name`*, `style`, `decoration`, `dialect` |
| `read_proc_docs` | Structured docs for every proc: parameters, docstring, inferred traits | `source`*, `dialect` |
| `update_docstrings` | Insert docstring stubs above every undocumented proc | `source`*, `style`, `decoration`, `dialect` |
| `unminify_error` | Translate minified Tcl/iRule errors using a symbol map | `error_message`*, `symbol_map`*, `minified_source`, `original_source` |
| `set_dialect` | Set active Tcl dialect | `dialect`* |
| `fakecmp_which_tmm` | Which TMM a connection tuple maps to | `tmm_count`*, `src_addr`*, `src_port`*, `dst_addr`*, `dst_port`* |
| `fakecmp_suggest_sources` | Client address and port pairs that reach each TMM | `tmm_count`*, `count`, `dst_addr`, `dst_port` |
| `irule_with_context` | Bundle each iRule in a BIG-IP config with the objects it references | `config_text`, `config_paths`, `rule_path`, `format`, `transitive` |
| `help` | Feature catalogue | `topic`, `dialect`, `limit` |
| `xc_translate` | iRule to F5 XC translation | `source`*, `output_format` |
| `explain_flow` | Narrate a captured session (pcap) against a BIG-IP config | `pcap_path`*, `config_text`, `config_paths`, `use_tshark`, `keylog_path`, `tshark_filter`, `max_event_body_lines`, `simulate` |
| `tk_layout` | Tk widget tree extraction | `source`*, `dialect` |
| `irule_cfg_paths` | Control-flow paths through an iRule, for test planning | `source`* |
| `suggest_datagroup_extractions` | Find if/switch patterns that can move to data-groups | `source`* |
| `generate_irule_test` | Generate an iRule test script with CFG paths and multi-TMM detection | `source`* |
| `spectcl_check` | Validate a SpecTcl pack in the deterministic sandbox; `tier` and `trust` preview how it would install, and the `provenance` result reports what they resolve to | `source`*, `dialect`, `tier`, `trust` |
| `spectcl_expand` | Expand a SpecTcl pack to its canonical straight-line form | `source`* |
| `spec_import` | Derive command version ranges from local release snapshots | `snapshots`*, `dialect`, `package`, `complete_history` |

Arguments marked `*` are required. Every `dialect` argument takes a name from
the [selectable environment catalogue](../../generated/environments.md).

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
