# RELEASE_NOTES.md (926e52022d) against the facts

Measured on 3a91faa0fe (the files of `rust` 63039a618b) and v2.2.7, both built here. "Body" is the text of #3753.

## Must change: wrong, or promises more than we measured

1. **"A rename now checks the whole program and is refused, with the reason, where it can't reach every use."** Too much. #3745 and #3755 hold renames that still break a program without a warning.
   Better: "A rename now checks the files that belong together and is refused, with the reason, where it finds a use that it can't change. Rare forms remain, see Known issues."
2. **"Scripts nested in brackets no longer double the time with each level"** Not true against v2.2.7. `set r1 [catch {set r0 [catch {…}]}]` takes `tcl diag` 0.4 s at 8, 11 and 14 levels in v2.2.7. Now it takes 0.9 s, 5 to 6 s and 44 s; `tcl opt` takes over 60 s at 14 levels. PR 7's head (4897fe229e) already does that, so it is no fault of the last PRs. Nested `eval`, `uplevel`, `lmap`, `try`, `foreach`, `time`, `namespace eval` and `[id [id …]]` are flat in both. Five levels or fewer cost nothing.
   Better: delete that half sentence. Add to Known issues: "`tcl diag` and `tcl opt` get slow when `[catch {…}]` is nested more than about ten deep." (It has no issue number yet.)
3. **"wrong argument counts and unknown methods are reported for constructors, class methods, `my`, `next`, forwards and objects from other files"**
   - No report, on 8.6 or 9.0: `C new 1` and `C create o 1` with `constructor {a b}`; `C cm 1 2` with `self method cm {x}`; `C f` with `classmethod f {x}`; `[C new] f 1 2` for a forward; `[C new] m` without its argument. #3752 lists most of them.
   - Not new: `my m`, `next`, `$o m`, `C cn` (unknown class method).
   - New: objects of a class in another file (E002, W308), W159, W160, W315 for refused definition words, W127 for `[C new] configure -wrong`, W001 for `info class` and `info object`.
   Better: "**TclOO checks**: new warnings for a `next` that has nothing to call (W159), a `create` with the name of a live class (W160) and definition words that TclOO refuses (W315), and argument counts and unknown methods also for objects whose class is in another file."
4. **"The editor stays usable while a long rename is being checked."** True for the rename (hover 0.7 s at most). But a new procedure typed with all of Tcllib open makes the next hover wait about 66 s (v2.2.7: 42 s), in the edited file too.
   Better for the Known issue: "In a folder with hundreds of files, answers can wait longer after an edit than in 2.2.7, also in the edited file: with all of Tcllib open about 65 seconds instead of 42. (#3761)"
5. **"tcl diag … 500 small procedures takes 8 seconds instead of 30, and 16 instead of 105 for 1,000"** My files gave 3.7 s instead of 8.7, and 3.0 instead of 21 (one run each). The direction is right, the numbers belong to one file and one machine, and I can't find their source.
   Better: "`tcl diag` on a file with hundreds of small procedures is several times faster (1,000 of them: 3 seconds instead of 21 in one measurement)", or name the machine.
6. **Known issue "A rename doesn't see that files belong together … (#3745)"** The issue is **#3755**.

## Missing or wrong reference in Known issues

7. #3745: "A rename can still miss rare forms, such as a procedure called as `app::$f` or a variable whose name appears only as a value, as in 2.2.7. (#3745)"
8. #3755: "Renaming a procedure also changes a procedure of the same name in an unrelated script of the folder, as in 2.2.7. A script that computes the name can break. (#3755)"
9. "more than two minutes to check is refused": there is also a memory limit (`equal` is refused after 44 s, `tag` after 36 s). Better: "that would take more than two minutes or too much memory to check is refused. … (#3758)". "Opening a smaller folder can help" is right: `list` and `tag` work with only their module open. "Refused more often" should name #3731.
10. The W308 sentence belongs to **#3752**, not #3743. Add: "or for a class method that `self renamemethod` took away from a forward".
11. New false W210 in 2.2.8 (`ldap.tcl` 1546, `docstrip_util.tcl` 529): "W210 can be false after an unknown command in the body of `while {[command]}`, and beside `info exists` in a file that uses `interp delete`. (#3746)"
12. #3754: "W308 is false when a second, sourced file adds the method to the class, as in 2.2.7. (#3754)"
13. #3768: "In a folder where several scripts define the same names, a rename can be answered differently after a restart of the server. (#3768)"
14. **"With `--dialect tcl8.4`, `tcl opt` can replace a variable …"** On 8.6 the program of #3675 is right now, so this sentence fits. Other open miscompiles, all as in 2.2.7: #3744 (`switch $c abc {…}` where `$c` holds an option), #3718 (`set {a$b} [expr …]`; both reproduced today), #3751 (8.4 numbers), #3592 and #3751 (not repeated today). Better: "Rare programs can still be changed by `tcl opt`, as in 2.2.7. (#3592, #3675, #3718, #3744, #3751)"
15. #3757: `tcl diag` and `tcl opt` panic on an unclosed `[` with a no-break space after an open brace, as in 2.2.7. (Repeated today: both exit with 101.) "Hangs and crashes" lists "an unmatched brace", so one line is fair.

## Could change

16. Formatter: a trailing `;#` comment now stays on its command's last line (#3741). That gives new output for 497 of 1,561 Tcllib files, so people will see a diff. One line under Improvements.
17. "TclOO of Tcl 9.0 (…) in both runtimes": new in both are `classmethod` and `initialise`. The standalone runtime of v2.2.7 has `oo::singleton` and `oo::abstract` already, and private methods work in both runtimes of v2.2.7.
18. "some 200 ways": I have no list that shows the number. "Many" is safe.

## Checked and right

- 4,000 procedures into the bytecode VM: 1.5 to 1.7 s now. v2.2.7 was killed for lack of memory after 33 s here. "About two seconds" would be closer than "about a second".
- `interp cancel`, `array startsearch`, background error handlers, `timerate`, `foreachLine`, `readFile`, `writeFile`: missing or broken in v2.2.7's VM, work now.
- 169 argument counts (#3671), `tcl test` is new, W210 after `catch {uplevel #0 $script}`, `f5-query` text against #3231.
