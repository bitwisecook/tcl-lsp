# #3218 combined preparation on #3216's published review head

Local candidate `df2ec8c56a80fd0602f42a4554bac6808faad6e2` has tree
`93783ec87740ed4892d3e5088596e6de3dd6df06`. Its parents are
the approved indexed-alias correction `33d7b89533a5b5a30e1992d92c92421e0f341018`
and #3216's published `71a302c8d8016e5a4e2346e386c4680a0392bc67`.
The merge applied cleanly and preserves all 52 top-level TclVM CLI fixtures.
The published #3218 head remains `cc02bb57b14ae02105e5d277ba9f0ed4d4a1e9ef`.
Publication follows #3216's merged replay and independent acceptance.

`make rust-check` passed, including all 393 core command backings.
`make prep-pr` passed all 30 smoke tests. The fresh binaries and native version
paths are recorded in the replay JSON and in `products.sha256`. The native
comparisons cover C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, with
archived 8.6.16, 9.0.4 and 9.1b0.

- The 56 scoped comparisons passed. They cover 32 array ensemble runs across
  both runtimes, 16 TclVM ordered-locals runs and eight TclVM array-default
  storage runs.
- Eight additional TclVM comparisons passed for the promoted element alias.
  They compare the caught outcomes of both the pre-promotion refusal and the
  subsequent indexed write.
- Both runtimes passed all 32 inherited #3013 linked-cell and all 32 C241 dict
  ensemble comparisons.
- The 32 qualified array-arity mismatches reproduce the earlier
  `prep-5594cccae` receipt exactly. They stay recorded under #2545.
- The fresh CLI diagnostic/oracle probe ran all five profiles on the array
  ensemble fixture. The report includes the expected diagnostic and
  suppression output, with zero probe warnings.
