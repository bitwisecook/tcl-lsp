# Native Tcl replay for #2992 / C242

The fixture is the unmodified `notes/3040/builtin-dict-ensemble.tcl` at audit checkpoint `9d2aadad4ee6c518062542ddae3817153cd8e2ca`. Its Git blob is `f7b537063f6b228051bd7d7658799d622108d533` and its SHA-256 is `a52f8cbe3e9fd136eba1bcbe1120395f1ac6b17fc5fe21c4b7405b1e9fd59aa9`.

## Reproduction

Run in `/workspace/tcl-lsp-07-native`, a detached `origin/rust` worktree at `df34b7b46b0b44f0dd4c3923722d75fd8ec7a32b`.

```bash
bash tmp/native-replay/prepare.sh
bash tmp/native-replay/replay.sh
```

The preparation script sources `scripts/dev/agent-build-env.sh` and installs the current and archival Tcl releases using `make ensure-tcl-deps`. The archive manifest comes from the parent of `a68dcff15d2f495cb13d22a39343764b9beca5fb`. The parent of `3354e9bc4e758233f9322512f8be7d1d42407db0` has the same 9.0.4 and 9.1b0 rows and was used for their builds. The 8.6.16 setup resolved an exact system interpreter, so the captured replay uses a separate fresh build from the archived tag through the repository fetch script and the installer's configure flags.

The replay checks each executable's `info patchlevel` against its manifest before it runs the original Tcl script with `TCL_LIBRARY` unset. Each `captures/tcl<PATCHLEVEL>.meta` records the invocation, upstream tag and commit, and executable and fixture SHA-256. The adjacent `.stdout`, `.stderr`, and `.status` files retain the exact outputs and process status. `upstream-tag-commits.tsv` records the tag resolutions from the Tcl upstream Git remote.

## Results

| Tcl | Manifest | Exit status | Stdout bytes | Stderr bytes |
| --- | --- | ---: | ---: | ---: |
| 8.4.20 | Current | 1 | 0 | 527 |
| 8.5.19 | Current | 0 | 75 | 0 |
| 8.6.16 | Archive | 0 | 75 | 0 |
| 8.6.18 | Current | 0 | 75 | 0 |
| 9.0.4 | Archive | 0 | 75 | 0 |
| 9.0.5 | Current | 0 | 75 | 0 |
| 9.1b0 | Archive | 0 | 75 | 0 |
| 9.1.0 | Current | 0 | 75 | 0 |

The seven ensemble-capable pins returned identical stdout.

```text
user {supplied sample}
builtin 1
added {supplied sample} size 1
restored 1
```

Tcl 8.4.20 rejected `namespace ensemble` with `bad option "ensemble"` during `namespace eval`. The full stack trace is in `captures/tcl8.4.20.stderr`.
