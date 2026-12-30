# wtst
`tcl opt` inside tcltest scripts (rewritten since pull request 6, #3548). `SEED=1 N=600 python3 p.py 8.6 NEW OLD`; "wrong" must be 0.
Random `-setup`, `-body` and `-cleanup` scripts, nested tests, both call forms, tests in `if`, `foreach`, `namespace eval`, a procedure and `catch`. Each program prints its values, every test's result, the variables left and the counts of failed and skipped tests. The source text tcltest prints after a failed script is not compared. An arithmetic error before and after counts as the same (steward, 30 December).
