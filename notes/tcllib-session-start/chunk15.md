# Tcllib 2.0 session-start archive verification

The original failing session's `tmp/session-start.log` is absent from this Cloud instance, and the environment diagnostic history had no retained captures. The pre-provisioned Tcllib source was already present here.

The hook on `e0ab8f2b7` reported a failed download by URL and extracted a successful download without checking a digest. The official codeload archive decompressed to the same tar stream as `git archive` of the Tcllib release tag commit `2a63bf212cc6423efb7a39958596ae2a2333c266`. Its compressed SHA-256 is `c239f54cedc2fc11eb9fd5a7bbf2df1e12965937cd7fd1110e17383ec8f5e632`.

The hermetic regression failed before the fix. Candidate `d600a9198` on `codex/2.2.8-15-tcllib-hook` passed `make check-session-start`. It reports the final curl exit code and the URL after the retries, rejects the mock archive at checksum verification, completes the following setup step after a download failure, and extracts the valid mock archive after verification.

A real isolated `SESSION_START_STEPS=install_tcllib` run, with only the unused rsync prerequisite probe stubbed, downloaded the official archive, matched the pin, and installed the 86 MiB source tree with no warning or scratch download left. No mirror was required for this run. Full repository gates and merge replay remain pending.
