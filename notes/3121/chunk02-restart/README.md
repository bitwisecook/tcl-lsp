# Chunk 02 restart for #3121, #3122 and #3123

The test-only commit acf200214c starts at merged rust 504254ba69 and
reproduces all three W210 failures through the CLI regression surface.
The fresh baseline CLI replay covers 110 minimal fixture/profile pairs
and all 477 generated family fixtures on the validator's Tcl 8.6 profile.
Both JSON receipts include suppressed diagnostics.

The pinned native compatibility replays reproduce all 340 #3092 and 75
#3096 archived runs. The TSVs match the previously archived versions.

Independent review reproduced a missed warning after the no-match branch
of a regexp and another after replacing regexp with a computed alias.
The repair carries the matched scalar store only on the true branch and
checks the existing module dispatch and trace facts. The regressions
retain both warnings and the warning for an unrelated variable read in
the true branch.

The issue-native receipt covers 150 exact and control runs across five
pins. Tcl 8.4 does not initialise a missing increment target, and the
channel callback uses an info subcommand introduced in 8.6. The 20
computed-trace controls from #3096 match along with its earlier 75.
