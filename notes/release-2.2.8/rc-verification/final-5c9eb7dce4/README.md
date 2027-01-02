# 2.2.8 release candidate: replay on 5c9eb7dce4

Source: `rust` 5c9eb7dce4ad3452f97bd06b5b34e0aaf14771a9, the merge of #3860, frozen for the release. Its tree is the one of bed8bb4291, on which CI passed. Built on Linux x64 from an empty target folder with `cargo build --locked --release -p tcl-cli -p tcl-lsp-server`; the program reports `tcl 2.2.8-rc.3+g5c9eb7dc`. Hashes are in `provenance.json`.

[`run.sh`](../final-171cd3f04/run.sh) is the script of the replay on 171cd3f04, unchanged.

| Part | Checks | As recorded before | Different |
|---|---|---|---|
| Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 and Jim 0.84 | 417 | 417 | 0 |
| Diagnostics, CLI and language server | 255 | 230 | 25 |
| #940 | 91 | 91 | 0 |
| Completion (#2733) | 78 | 76 | 2 |
| Case file (#2288) | 23 | 23 | 0 |
| Editor | 52 | 50 | 2 |
| Pack in the editor (#2181) | 7 | 1 | 6 |

`compare.py` compares the saved results with those of 171cd3f04 row by row: every row is the same. So the 35 differences are the ones that [the README there](../final-171cd3f04/README.md) explains, and no new fault is among them.

`later.py` from there checks the examples of #2290, #3137, #3227, #3546, #3582 and #3741: all are right (`later.txt`).

## Editor

Run on the `ci` build of the same tree, on Linux x64.

- 80 runs that close and change files during requests: no hang and no outdated answer; the slowest took 0.7 s.
- 24 runs with a cancelled rename: right in all.
- 60 short requests while 120 open files are analysed again: all answered, 0.15 s at most.
- Quick dialect changes with ten open files, most of them cancelled (`dialect-storm.py`): 2,128 renames in 266 storms. All were answered. In the 2,032 whose edits were counted, no place is missing.
- **One known gap, accepted for 2.2.8:** "find references" can leave out a file right after a dialect change. That was so in 14 of 1,920 answers, and asked again each was whole. Chunk 17 finds it in 7 of 8 rounds when it asks within 150 ms. v2.2.7 has the gap too, and there a rename can also leave out a file: 2 of 34 in the steward's run, and 5 of 8 rounds in chunk 17's. Nothing is edited wrongly on the candidate. Chunk 17 files the issue, for later.

## Other sets on the same tree

- 648 programs with Tk widgets: all right. v2.2.7 gives 126 false T100 there and misses 72.
- 2,080 programs that pass outside input through a global: the same 1,540 reports as on c0b9ca2589.
