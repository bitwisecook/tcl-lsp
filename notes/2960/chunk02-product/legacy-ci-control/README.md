# C10 legacy fixture CI expectation

On `e12c87b7`, shard 5 ran 4,237 tests and reported one failure. Its CLI assertion expected silence on the shortened a3 fixture. The reported W210 starts at 12:12 on `$msg`. The exact fixture exits 1 in all five pinned Tcl shells at the same return read. The corresponding fixture that passes both `opts` and `msg` exits 0 and prints two blank lines on every pin. The original a0/a3 receipt remains separate. [CI assertion](shard-5-assertion.txt) · [Failed CI job](https://github.com/bitwisecook/tcl-lsp/actions/runs/49919416549/job/153853980539)

`4b35dd6a` updates that legacy test expectation and its explanation. The W210 product implementation is identical to the published head.

The exact legacy CLI group passes at `4b35dd6a`. The fresh product is clear on the two-name control in all five profiles and reports one unsuppressed W210 on `$msg` at 12:12 in each a3 comparison. [Passing CLI test](passing-cli-test.log) · [Fresh five-profile product](product-4b35dd6a.json)
