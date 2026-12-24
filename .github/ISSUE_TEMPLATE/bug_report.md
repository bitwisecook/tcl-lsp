---
name: Bug report
about: Something tcl-lsp gets wrong — attach an issue report so we can reproduce it
title: ""
labels: bug
---

## What happened

<!-- What you did, what you saw, and what you expected instead. -->

## Issue report

<!--
Paste the issue report below, or attach it as a file. It records the tcl-lsp
build, the dialect and how it was picked, the settings in effect, every file
the analysis read for your file and why, and what the server answered. We can
rebuild your workspace from it with `tcl report --replay`.

Make it one of two ways:

- VS Code: put the cursor where the problem shows, then run
  "Tcl: Generate Issue Report" from the Command Palette.
- Command line:   tcl report path/to/file.tcl:LINE:COL -o report.md
  (LINE and COL count from 1; leave them off if the position does not matter.)

If a diagnostic is the problem, `--minimize CODE` reports the smallest version
of the file that still raises it.

The report contains the source of the named file and of every workspace file
its load tree reads, but no other workspace file. Paths are relative to the
workspace, your home directory becomes ~, and it holds no environment
variables or credentials. Read it before you post it.
-->

## Anything else

<!-- Editor and version, operating system, or anything the report cannot show. -->
