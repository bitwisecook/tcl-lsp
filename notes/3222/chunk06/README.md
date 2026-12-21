# Independent native controls for #3222

The 50 paired rows compare variable and literal increment operands against
Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Each row records stdout,
stderr, exit status and the result through source for both forms.

Four pairs differ. Tcl 9.0.5 and Tcl 9.1.0 both widen a local scalar
with the variable operand at signed 64-bit maximum plus one and
signed 64-bit minimum minus one. The corresponding literal operand wraps.
The local array-element cases, both in-range edges and ordinary inputs
agree in every pair. The older Tcl pins agree for all cases in the matrix.

This is a native oracle receipt. Product reproductions, regression tests
and the fix are owned by chunk 04 under Q00.28.

## Independent product replay baseline

The fresh CLI from the earlier clean `rust` merge `8b5d92673c073bad4fc6ead95230e2b6c70befc9` serves as a fail-first check for this runner. It passes 192 of 200 comparisons. Both signed scalar edges with variable amounts fail under Tcl 9.0.5 and 9.1.0, with one failure per matching dialect and one per generic dialect. All literal, array-element, in-range and ordinary controls agree. The independent current-base witness at `fcdd6e7e4` is in the [chunk 03 baseline](../chunk-03-baseline/README.md).

`product.py` checks both operand forms with quoted command substitutions against the archived Tcl outcomes. Each optimiser call receives separate input files. The runner extracts the rewritten programs at comment boundaries and compares each program when executed directly and through `source`, including status, stdout, stderr and the source result. The JSON records rewrites, the product SHA-256 digest, and the `tcl_probe.py --require-fresh` output. The same runner will verify the actual #3222 merge under A00.50.

```sh
python3 notes/3222/chunk06/product.py \
  --checkout /path/to/clean/checkout \
  --binary /path/to/clean/checkout/target/debug/tcl \
  --tcl-bin /path/to/pinned/tcl/bin \
  --native notes/3222/chunk06/native.json \
  --output /path/to/output.json
```

## Independent replay on the actual #3226 merge

PR #3226 merged at `3d8c5262f64b0b881567f9fb5ac74984c02467fb`. The merge's first parent is `fcdd6e7e4d80b32c6e5aba38ec47f59e747242c2`. Its second parent is the reviewed head `7e05805ebf2720722bfa9ef0074a5a67aeff0332`, and both have the same source tree `4664502fb1681e3af542eaa85df436ab07840025`. All eight required checks passed. [Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3226#issuecomment-7910461518) · [Required CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50790033088)

A detached worktree at the merge built the CLI from an empty target directory. After the initial build reported missing worktree-local dependencies, `make ensure-bigip-control-rs` fetched the pinned sources and the locked build succeeded. The working tree was clean before and after the build. The product SHA-256 is `2ddb3d4bcd1e9e507cb72aa67ffc823e1407191799fe9655196951b0d7326bc4`. The diagnostic probe passed `--require-fresh` and recorded `stale: false`.

All 200 comparisons match the independently pinned Tcl output. The five pinned interpreters cover both signed wide boundaries with each amount spelling, both in-range boundaries, ordinary values, and scalar and array-element slots. Matching-release and generic optimiser profiles agree on direct and sourced execution, including status, stdout, stderr and the captured source result. All eight comparisons that failed on the earlier baseline pass on the merge. [Merged matrix](product-merged-3d8c5262f.json.gz)

```sh
source scripts/dev/agent-build-env.sh
make ensure-bigip-control-rs
cargo build --locked -p tcl-cli
```

On the same freshly built CLI, a second runner replays the two owner fixtures for bare and relative-qualified renamed increment heads. With O100 enabled, all 20 matching-release and generic comparisons match their native originals, both directly and through `source`. [Renamed-head runner](renamed-heads.py) · [Merged controls](renamed-heads-merged-3d8c5262f.json.gz)
