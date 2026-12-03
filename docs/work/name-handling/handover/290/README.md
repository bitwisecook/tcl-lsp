# 290 · LSP session, handlers and transport

## Survey

The starting server has 120 files with inherent `Backend` methods. Its
fields already cluster in `BackendState`, with separate ownership for
documents, the database, diagnostics and configuration. JSON-RPC service
and stdio transport, native and browser request scheduling, and client calls
currently sit beside feature handlers. Twenty-one source files spell
`salsa::`. Workspace publication currently schedules diagnostics and
reference refresh directly.

The design places feature inputs in the session and requires that the
database stop naming IDE feature queries. Item 286 owns that database
boundary. The survey will refresh the database and feature seams after
item 289. Today the server uses the retained registry and reload logic.
Generation-backed pack inputs and file facts follow items 480 and 484.

## Work packages

1. Separate host-independent dialect precedence, configuration layering
   and rename planning into `tcl-session`. Keep the LSP client messages
   and transport types with server code. Wire the same session policy
   into the CLI and MCP where they select these settings.
2. Introduce the client and command interfaces in the current server
   before moving the state. Preserve request cancellation, deferred
   operations, publication currency and host-specific runtime behavior.
3. Extract `tcl-lsp-session` with database and pack state. Move
   path and position helpers to the session and narrow DB consumers
   to owned operations. Route workspace invalidation through the session
   so diagnostics and navigation can subscribe at their own level.
4. Extract the documents, workspace, diagnostics, navigation and
   commands handlers in rank order. Move feature calls to free functions
   over the session. Route feature domain behavior through the adapters
   from item 289, and keep command-domain tooling in the commands host.
5. Keep protocol/service, capability registration and stdio in the
   transport. Drive handler tests through an in-memory client sink and
   keep JSON-RPC tests at the actual native, browser and WASI seams.
6. Apply the item 280 checklist, regenerate the Cargo deny block and
   check root and host lockfiles. Record clippy, xtask gates and named
   integration comparisons, browser and WASI host tests, dependency
   cones, edit rebuild counts and request latency.

## State on 3 December 2026

Initial survey only. Update against the item 289 tree before moving
server code.
