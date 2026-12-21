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
