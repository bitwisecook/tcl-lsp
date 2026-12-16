# P67 debug profile observation

A freshly linked test-profile `tcl` on the C86 branch at `fa850d9e4` occupied 420,873,288 bytes. `readelf -W -S` attributed 173,701,398 bytes to its `.debug_*` sections. The workspace explicitly uses line tables for `profile.test`. The per-worktree build helper disables debuginfo for `profile.dev`, which is a separate profile.

This measures a contribution to test-profile disk size. The original optimisation slowdown still needs same-revision build/test sequences in isolated targets, paired `tcl opt` timings with the optimiser profile pinned, and a comparison of the compiler profiles and resolved features.
