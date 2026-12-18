# Wasmtime advisory blocker on the synced C242 head

The exact C242 head `1583be928b9a6827fe67a3b6f8b8d6f41de41552` passed review with no findings or open threads. Its [cargo-deny job](https://github.com/bitwisecook/tcl-lsp/actions/runs/50280167630/job/155084151182) reported RUSTSEC-2026-0691, RUSTSEC-2026-0692 and RUSTSEC-2026-0693 against Wasmtime 51.0.1. The root lockfile matches base `de0b719b4`. The advisories cite 51.0.2 as fixed. There are also engine and CLI-tool pins.

The C242 product diff is unchanged after #3182. The steward is coordinating a separate dependency update through Q07.5. [Exact-head review](https://github.com/bitwisecook/tcl-lsp/pull/3061#issuecomment-7780647681) · [PR evidence](https://github.com/bitwisecook/tcl-lsp/pull/3061#issuecomment-7838323884) · [Whiteboard](https://github.com/bitwisecook/tcl-lsp/blob/5eabbe196/WHITEBOARD.md)
