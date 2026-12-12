# Triage of the v2.2.7 re-check observations

The original reports were about keyword tokens (#2532), Tcl 8.6 compatibility diagnostics (#2574), and pack-command arity (#2242). Their completed statuses stand. These checks used fresh CLI and LSP binaries from the #2822 candidate based on `cdf9d6e100`. The candidate changes computed-key update liveness and has no changes in pack loading, command resolution, or editor hover. C Tcl releases were 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

For pack cases, run from the fixture directory containing `.tcl-lsp` so the CLI and server see the same pack. `$probe` is `.claude/skills/tcl-probe/tcl_probe.py` in the build worktree. `$tcl` and `$server` are the fresh binaries.

```bash
python3 "$probe" diag fixture.tcl --tcl-bin "$tcl" --dialect tcl9.0 --require-fresh --show-suppressed
python3 "$probe" lsp diagnostics fixture.tcl --server-bin "$server" --language-id tcl9.0 --require-fresh --settle
```

## C218: formal parameters of a SpecTcl procedure definer

Use the [#2532 pack](https://github.com/bitwisecook/tcl-lsp/issues/2532) with `MyDef foo {a} { puts $a }`. The pack declares `DEFINES_PROCEDURE`, `ParamList`, and `Body`. W210 points to the command head in both CLI (1:1) and settled LSP (0:0). Adding `analyser_hook -native Proc` leaves the warning. Adding `lowering_hook -native Proc` as well lets the existing procedure lowering bind `a` on Tcl 8.6 and 9.0 in the CLI and on 9.0 in LSP. With both hooks, changing the body to `{ puts $absent }` still warns on the read, at CLI 1:22 and LSP 0:21 under 9.0.

For the runtime control, use the following definer implementation. The issue's no-op implementation served the semantic-token reproducer. All five shells print `bound` with this implementation and raise `can't read "absent": no such variable` when the body reads `$absent`.

```tcl
proc MyDef {name formals body} {uplevel 1 [list proc $name $formals $body]}
MyDef foo {a} { puts $a }
foo bound
```

Defer the separate gap to the procedure-definition contract for loadable packs. The declaration needs to carry the relationship between the formal list, the body, and its new procedure frame into normal lowering. Applying a binding rule to every `ParamList` position would claim that a command makes a frame based solely on a word's role.

## C219: an unreachable TclOO shim masks W123

Use the [#2574 snippet](https://github.com/bitwisecook/tcl-lsp/issues/2574) under 8.6 and 9.0. The 8.6 profile issues W002 with the helper-namespace explanation. The 9.0 profile has no command diagnostic. The original snippet's unset `ws` raises first in C Tcl. Prepend `set ws object` to exercise command lookup. With that setup, C Tcl 8.6–9.1 raises `invalid command name "callback"`. The exact shim cannot be installed before TclOO on the pinned 8.4 and 8.5 shells.

With `ws` bound and the shim removed, the same `after 300 [callback Runtime $ws]` call draws W123 at 2:12 in CLI and 1:11 in settled LSP under 9.0. Adding the shim makes the warning disappear. A call inside a method works in the pinned 8.6, 9.0 and 9.1 shells with the shim present, and is quiet in CLI and LSP under 9.0.

```tcl
oo::class create Example {
    method Runtime {} {return}
    method start {ws} {return [callback Runtime $ws]}
}
puts [[Example new] start object]
```

This is a W123 resolution gap on the Tcl 9.0 profile. W002 reports release availability, and Tcl 9.0 supplies this command within a method. Defer the resolution change to the command-existence oracle. Its user-definition fallback in `analyser/diagnostics/unresolved.rs` currently accepts a live same-tail definition without consulting the call's qualified candidates.

## Pack hover without a hover block

Use the [#2242 pack and `bad.tcl`](https://github.com/bitwisecook/tcl-lsp/issues/2242). E002 stays at CLI 3:1 and settled LSP 2:0 on 9.0. Probing hover at 2:0 returns `NO_HOVER`; 2:4 returns subcommand help for `cad box`. Adding `hover { summary {CAD package command} }` to the pack command gives command help at 2:0 and leaves both the subcommand help and E002 intact.

```bash
python3 "$probe" lsp hover bad.tcl 2 0 --server-bin "$server" --language-id tcl9.0 --require-fresh
python3 "$probe" lsp hover bad.tcl 2 4 --server-bin "$server" --language-id tcl9.0 --require-fresh
```

The current command-hover renderer requires authored hover metadata. The pack's arity and subcommand metadata already work independently. Defer synthesising a fallback hover from those fields as a separate editor enhancement.
