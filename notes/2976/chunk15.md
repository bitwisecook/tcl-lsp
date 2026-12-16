# Cargo smoke selection handoff

The archived P35 candidate and the three P36 patch files each passed `git apply --check` at `e0ab8f2b7` as independent inputs. There is no chunk 15 product branch for #2976.

P35 caches the parsed representation of each Rust source across smoke target contexts. The candidate contains a parse-reuse fixture. Prove the fixture fails before the cache and passes after it, verify the manifest membership is identical, then record cold scanner CPU time and parse counts for `cargo xtask smoke-targets check` and `run`.

P36 changes the retry when build-script contexts overlap. Run the archived target-retry fixture first. Validate one build for the explicitly configured host context and the intended fallback for genuine ambiguity in the implicit context. The ordinary Cloud smoke gates for C86 and C189 completed without the explicit-target overlap retry, so those gate passes do not cover the issue's reproducer. Preserve the selected test counts and runtime environment while measuring each Cargo invocation.
