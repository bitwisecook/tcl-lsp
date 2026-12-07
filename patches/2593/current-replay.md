# External autoload replay on the current CLI

The CLI was built from `c24f57fe9` plus the C75 registry-arity edit. Its binary checksum is in `current-product.sha256`.

```sh
fixture=/tmp/tcl-since-225/2593/check/ws
target/debug/tcl report "$fixture/main.tcl" --root "$fixture" -o /tmp/tcl-since-225/2593/current-before.md
target/debug/tcl report --replay /tmp/tcl-since-225/2593/current-before.md
```

The report succeeds. Replay exits 1 with unchanged source. Its only diff is the target's path from the temporary workspace root. The stable original `tclIndex` points to the same external index in both runs. Tcl 8.6.18 and 9.0.4 execute the source, including autoload, with exit zero and empty stdout and stderr. This is report metadata, with no Tcl rewrite involved.

```diff
-        "target": "../outside/external.tcl",
+        "target": "../../tcl-since-225/2593/check/outside/external.tcl",
```

The edge additionally exposes an absolute external `tclIndex` where the index lives outside both workspace and home. The current report redactor rewrites only those two prefixes. The fixture's source also contains that path verbatim because source is intentionally preserved. Track path metadata separately from source capture, and test that a changed target still yields a replay diff.

The supported `make ensure-vscode-test-deps` exited 2 after its package installer failed with `List directory /var/lib/apt/lists/partial is missing. - Acquire (30: Read-only file system)`. No display, Xvfb or cached VS Code host is available. The desktop CI partition remains the execution route for the staged VS Code test. Node v26.14.0 is available with the session build environment loaded.
