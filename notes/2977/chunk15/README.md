# P37 differential subprocess capture

The archived test-first patch applies to `e0ab8f2b7`, whose `harness.rs` blob matches the patch base. The archived fix's docs context predates the expanded #2202 oracle note. Its source, dependency and lockfile hunks still apply.

The direct harness build at `5ecf428c8` reproduced both failures. Large writes to stdout and stderr blocked the child until the two-second timeout. After the direct shell exited, a descendant held the pipes open past the 100 ms deadline and the harness returned a successful result once the descendant finished. The existing true-timeout and signal controls passed.

Candidate `b4323ac17` on `codex/2.2.8-15-2977` adapts the Unix draft and avoids waiting after a failed kill unless the child already exited. A standalone Cargo harness pointed at the real `harness.rs` with the pinned `nix 0.32.0` dependency. All 17 tests passed, including large and short output, nonzero exit, signalling, true timeout and both descendant pipe cases.

The Unix candidate is published for review and handoff. The remaining work is a cancellable Windows capture transport and native Windows verification. See [the portability review](../../p37/portable-review.md) for inherited writer and cancellation controls. Full repository gates are pending.

The same Unix candidate ran the five pinned Tcl shells on a script that writes 262,144 stdout bytes and 262,145 stderr bytes before exit 7. All five preserved both streams byte for byte and reported the nonzero status.
