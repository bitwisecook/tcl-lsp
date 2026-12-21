# A document analysed under a pack-declared dialect loses the pack's commands on every analysis after the first

## Summary

A workspace-tier `.tclspec` pack declares an `environment` (a dialect of its own) plus a
few commands, one of them carrying a script-word role (`arg 0 -role Body`). As soon as a
document is *routed to that pack-declared dialect* — by the extension the environment
claims, or by a `# tcl-dialect:` directive naming it — the pack applies to the first
analysis of that document and to no analysis after it:

- the first analysis is correct: commands known, `Body`/`Expr` words descended into;
- every later analysis (one keystroke is enough) reports `W123 Unknown command` for the
  pack's own commands and emits each braced word as a single `string` semantic token.

The same file analysed under a shipped dialect — identical content, identical pack, same
session, just without the routing — stays correct across the same edits.

It does not recover: further edits, closing and reopening the document, clearing or
re-setting the session dialect override, and forcing a pack reload
(`tcl-lsp/specPacksReloaded` with `changed: true`) all leave it broken. Only a server
restart restores it, until the next keystroke.

Workaround for pack authors: **declare no `environment` at all**. The commands then live
in the ordinary Tcl dialects and survive re-analysis. The cost is the environment's other
services — the dialect itself, and the `file_extension` advertisement the editor uses to
map the extension onto a language.

## Environment

- tcl-lsp server `2.2.5+g3b5eba8a` (from `initialize` → `serverInfo`)
- VS Code extension `bitwisecook.tcl-lsp` 2.2.5, linux-x64
- VS Code <fill in version>, Remote-WSL (WSL2, Linux 6.18)
- Reproduced by driving the bundled `server/linux-x64/tcl-lsp-server` over stdio, so the
  editor is not involved.

## Reproduction

**`.tcl-lsp/bugrepro.tclspec`**
```tcl
speclib bugrepro 2.0 {
    environment bugrepro {
        display_name {Bug Repro}
        core tcl 9.0
        file_extension brp -name {Bug repro file}
    }
    command myblock {
        arity 1
        arg 0 -role Body
    }
    command other {
        arity 1
        arg 0 -role Expr
    }
}
```

**`probe_dir.tcl`** — routed to the pack's dialect by the directive:
```tcl
# tcl-dialect: bugrepro
myblock {
    myblock {
        set x 1
    }
    other {
        expr {$x > 1}
    }
}
```

**`probe.tcl`** — the control: byte-identical minus the directive, so it stays on the
shipped default dialect.

(Naming the file `probe.brp`, so the pack's own `file_extension` row routes it, triggers
the bug just as the directive does.)

**`repro.py`** — minimal LSP client: initialize on the directory, `didOpen` the probe as
`languageId: "tcl"`, wait for the pack to load, then request
`textDocument/semanticTokens/full` as opened, after a one-character edit, and after a
session dialect override, printing published diagnostics as they arrive. Answering the
server's `workspace/configuration` request is required, otherwise nothing is analysed.

```python
#!/usr/bin/env python3
import json, subprocess, sys, threading, time, queue, os

SERVER = sys.argv[1]                       # path to tcl-lsp-server
ROOT   = os.path.dirname(os.path.abspath(__file__))
DOC    = os.path.join(ROOT, os.environ.get("PROBE", "probe_dir.tcl"))
TEXT   = open(DOC).read()

p = subprocess.Popen([SERVER], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                     stderr=subprocess.DEVNULL)
lock, msgs = threading.Lock(), queue.Queue()

def send(o):
    b = json.dumps(o).encode()
    with lock:
        p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(b) + b); p.stdin.flush()

def reader():
    while True:
        hdr = b""
        while b"\r\n\r\n" not in hdr:
            c = p.stdout.read(1)
            if not c: return
            hdr += c
        n = int([l for l in hdr.decode().split("\r\n")
                 if l.lower().startswith("content-length")][0].split(":")[1])
        m = json.loads(p.stdout.read(n))
        if "id" in m and "method" in m:        # server -> client request
            if m["method"] == "workspace/configuration":
                send({"jsonrpc": "2.0", "id": m["id"],
                      "result": [{} for _ in m["params"]["items"]]})
            else:
                send({"jsonrpc": "2.0", "id": m["id"], "result": None})
        else:
            msgs.put(m)
threading.Thread(target=reader, daemon=True).start()

send({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
    "processId": None, "rootUri": "file://" + ROOT,
    "workspaceFolders": [{"uri": "file://" + ROOT, "name": "repro"}],
    "capabilities": {
        "workspace": {"configuration": True},
        "textDocument": {"semanticTokens": {
            "requests": {"full": True},
            "tokenTypes": ["namespace","type","class","enum","interface","struct",
                           "typeParameter","parameter","variable","property","enumMember",
                           "event","function","method","macro","keyword","modifier",
                           "comment","string","number","regexp","operator"],
            "tokenModifiers": [], "formats": ["relative"]}}}}})
init = msgs.get(timeout=30)
print("serverInfo:", json.dumps(init["result"].get("serverInfo")))
types = init["result"]["capabilities"]["semanticTokensProvider"]["legend"]["tokenTypes"]
send({"jsonrpc": "2.0", "method": "initialized", "params": {}})
send({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
    "uri": "file://" + DOC, "languageId": "tcl", "version": 1, "text": TEXT}}})
time.sleep(5)                                  # let the pack load

def tokens(tag, text):
    send({"jsonrpc": "2.0", "id": 99, "method": "textDocument/semanticTokens/full",
          "params": {"textDocument": {"uri": "file://" + DOC}}})
    t0 = time.time()
    while time.time() - t0 < 15:
        try: m = msgs.get(timeout=2)
        except queue.Empty: continue
        if m.get("method") == "textDocument/publishDiagnostics" and \
           m["params"]["uri"].endswith(os.path.basename(DOC)):
            print("%-24s diagnostics: %s" % ("", [(d.get("code"), d["message"])
                                                  for d in m["params"]["diagnostics"]]))
        if m.get("id") != 99: continue
        d = (m.get("result") or {}).get("data") or []
        L, line, col, out = text.splitlines(), 0, 0, []
        for i in range(len(d) // 5):
            dl, dc, ln, tt, _ = d[i*5:i*5+5]
            line += dl; col = col + dc if dl == 0 else dc
            out.append("%s=%s" % (L[line][col:col+ln], types[tt]))
        print("%-24s %2d tokens :: %s" % (tag, len(d)//5, "  ".join(out)))
        return
    print(tag, "timeout")

tokens("first analysis", TEXT)
EDITED = TEXT + "\n"
send({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
    "textDocument": {"uri": "file://" + DOC, "version": 2},
    "contentChanges": [{"text": EDITED}]}})
time.sleep(3)
tokens("after one edit", EDITED)
send({"jsonrpc": "2.0", "method": "workspace/executeCommand", "params": {
    "command": "tcl-lsp.setSessionDialectOverride", "arguments": ["tcl9.0"]}})
time.sleep(3)
tokens("after dialect override", EDITED)
p.kill()
```

Run both:

```
PROBE=probe_dir.tcl python3 repro.py /path/to/server/linux-x64/tcl-lsp-server
PROBE=probe.tcl     python3 repro.py /path/to/server/linux-x64/tcl-lsp-server
```

## Observed

`probe_dir.tcl` — routed to the pack's own dialect:

```
                         diagnostics: [('W210', "Variable 'x' is read before it is set")]
first analysis            9 tokens :: # tcl-dialect: bugrepro=comment  myblock=function  myblock=function  set=function  x=variable  1=number  other=function  expr=function  {$x > 1}=string
                         diagnostics: [('W123', "Unknown command 'myblock'"), ('W210', "Variable 'x' is read before it is set")]
after one edit           10 tokens :: # tcl-dialect: bugrepro=comment  myblock=function  {=string  myblock {=string  set x 1=string  }=string  other {=string  expr {$x > 1}=string  }=string  }=string
after dialect override   10 tokens :: (unchanged - still collapsed)
```

`probe.tcl` — same content, shipped dialect:

```
                         diagnostics: [('W210', "Variable 'x' is read before it is set")]
first analysis            8 tokens :: myblock=function  myblock=function  set=function  x=variable  1=number  other=function  expr=function  {$x > 1}=string
                         diagnostics: [('W210', "Variable 'x' is read before it is set")]
after one edit            8 tokens :: myblock=function  myblock=function  set=function  x=variable  1=number  other=function  expr=function  {$x > 1}=string
after dialect override    8 tokens :: (unchanged - still correct)
```

Note the `W123 Unknown command 'myblock'` coming *back* on the second analysis of the
routed document: the whole pack, not just its argument roles, is missing from that
analysis. Hover on the command word still returns the pack's documentation throughout,
so the specs remain loaded in the registry.

## Expected

The routed document should behave like the control: the pack's commands stay known and
their `Body`/`Expr` words stay analysed for every analysis, not only the first.

## Control: shipped commands are unaffected

Same session shape, a document containing `proc` / `foreach` / `expr`:

```
first analysis           11 tokens :: proc demo foreach x {1 2} set y expr $x + 1
after one edit           12 tokens :: proc demo foreach x {1 2} set y expr $x + 1 ?
```

## What it looks like in the editor

An in-house DSL pack that declares its own dialect and claims its own file extension:
highlighting inside every block is correct when the window is reloaded with the file
open, and collapses to grammar-only colouring at the first keystroke or the first time
the active editor changes. `Tcl: Restart Language Server` brings it back for one more
keystroke. Removing the `environment` block from the pack makes it stable — which is
what makes the environment, rather than the file extension or the roles, the variable
that matters.

## Possibly related, found while narrowing this down

Happy to file these separately if they are worth their own issues:

1. An `environment` that declares `editor_identity tcl` is rejected as a whole —
   `two environments select the editor identity 'tcl'; nothing from this registration is
   loaded` — which silently costs the pack its dialect. `tcl` is the only sensible
   editor identity for a Tcl-syntax DSL, since a pack cannot mint a language id.
2. `ambient <pkg> <version>` in a pack environment does not floor a package the shipped
   registry does not know, so commands carrying `required_package <pkg>` stay inactive
   with `W120` in files that cannot say `package require` (a DSL evaluated in a safe
   child interpreter).
3. A command's `dialects <name>` row naming a dialect the same pack declares is dropped
   as an unknown dialect, so pack commands cannot be scoped to the pack's own dialect.
   Combined with 2, there is no way to confine a pack's commands to its own files.
4. On the client side, `tclLsp.dialect`, the `Select Dialect` picker and the
   `# tcl-dialect:` directive all filter candidate names through a hardcoded list of the
   19 compiled dialects (`out/extension.js`), so a pack-declared dialect can never be
   selected or displayed from the editor, even though the server accepts it.
