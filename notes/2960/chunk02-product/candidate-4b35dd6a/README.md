# Gates for the legacy C10 expectation update

Published head `4b35dd6a9891230ec522b77be0e171817a8ad834` on PR #3075 contains the expectation correction for the only failure in the preceding CI run. Its upstream sync is `13bd4b78`. The production files are byte-identical to the preceding PR head `e12c87b7`.

Both `make rust-check` and `make prep-pr NPROC=4` passed with an isolated target. Prep completed all 30 smoke tests, including 14 settled LSP smoke tests. The tracked checkout remained clean. The fresh five-profile CLI and native comparison for the affected fixture is in [legacy-ci-control](../legacy-ci-control/).
