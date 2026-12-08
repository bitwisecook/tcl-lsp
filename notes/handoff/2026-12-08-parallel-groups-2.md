# Parallel work groups, second split (2026-12-08)

Groups 1–5 are in notes/handoff/2026-12-08-parallel-groups.md. These cover every remaining unclaimed issue,
split by the code each touches. #2269 belongs with group 2 (its #2275 is blocked on it). #2189 stays with its
existing handoff (C102). Statuses change to `other chat` only when an agent claims its group.

| Group | Area | Issues |
| --- | --- | --- |
| 6 | W210 read-before-set and variable existence | #2117 #2142 #2246 #2286 #2290 #2335 #2371 #2372 #2374 #2441 #2576 #2658 |
| 7 | Dead stores, liveness and store forwarding | #2216 #2259 #2262 #2263 #2264 #2268 #2305 #2327 #2370 #2410 #2415 |
| 8 | Interprocedural evidence and call-site folding | #2118 #2134 #2143 #2207 #2218 #2324 #2332 #2339 #2386 #2390 #2394 #2407 #2408 #2522 #2551 |
| 9 | Release-dependent values, numerics and encoding | #2125 #2129 #2163 #2177 #2234 #2248 #2373 #2430 #2431 #2483 #2485 |
| 10 | Loops, CFG and value/type diagnostics | #2243 #2307 #2382 #2384 #2387 #2427 #2437 #2438 #2451 #2452 #2453 #2555 #2577 |
| 11 | Standalone runtime (runtime/rust) and AOT/escape | #2167 #2172 #2179 #2311 #2314 #2330 #2343 #2344 |
| 12 | TclVM remainder | #2127 #2160 #2202 #2289 #2292 #2315 #2316 #2333 #2443 #2444 |
| 13 | Registry, packs, stubs, SpecTcl and tooling | #2130 #2181 #2270 #2272 #2301 #2302 #2303 #2365 #2366 #2423 #2424 #2524 #2547 #2593 |
| 14 | TclOO references and completion | #2584 #2589 #2596 #2608 #2611 #2733 |
| 15 | iRules and BIG-IP evidence | #2151 #2165 #2356 #2413 |
| 16 | Performance (after correctness) | #2295 #2456 #2543 #2546 and P findings |

Shared-code cautions: groups 6 and 7 both reach `tcl-compiler/src/ssa.rs`; group 7 owns def/use and liveness,
group 6 owns the existence harvest. Groups 2 and 12 share `tcl-vm`. Group 14 shares the reference owner with
group 4's #2599. Merge `rust` often and keep each PR to one issue.
