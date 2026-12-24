Fixed by #3509, merged as `bdd432388`. Replayed on a clean build of that merge, in its own worktree and target directory.

- A script that writes 262,144 bytes to stdout and 262,145 to stderr and then exits 7: the merged harness returns both streams exactly and the error status on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The harness before the merge (`113a5c631`) reports `Timeout` for all five.
- `cargo test -p tcl-fuzz`: 115 of 115. This covers large and small output, exit status, signals, a backend that never exits, one that closes its pipes and keeps running, one that writes without end, and a descendant that holds the pipes open.
- Windows: the same `std`-only code passes `cargo check` for `x86_64-pc-windows-msvc`. It has not been run there.

Known limit: a descendant that holds a pipe open past the deadline also keeps one reader thread until it writes or exits.

