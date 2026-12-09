namespace eval lib {}
proc lib::init {} { interp create child }
proc lib::run {s} { interp eval child $s }
