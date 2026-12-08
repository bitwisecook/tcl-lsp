# Test cache ownership for #2547

The original `tcl-spectcl-cache-test-PID` implementation is gone. The earlier isolated fallback replay on rust wrote nine compiled packs to the emulated XDG user cache and left a bundled-test scratch directory. The staged test reruns the exact fallback in a subprocess with owned `TMPDIR` and `XDG_CACHE_HOME`, removing inherited SpecTcl overrides. It checks that one fixture ran and that it left no cache or scratch entries.

The proposed unit-test fix uses an owned scratch guard and disables the process disk cache by default only in the unit-test build. Existing explicit disk-positive redirect tests continue to exercise the cache, and the product cache retains its configured behaviour. Dependent and integration test builds still need explicit ownership. A subprocess owner must outlive the child, and the shared redirect must preserve ordered access. See #2302 for the distinct parallel redirect concerns.

The patches apply in sequence to an off-tree copy. Cargo has not run.
