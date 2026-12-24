# `lremove`, and the integer reads of commands that take a C `int`
proc c s {catch {uplevel 1 $s} m o; puts "$s: $m [expr {[dict exists $o -errorcode]?[dict get $o -errorcode]:{}}]"}
foreach s {{lremove} {lremove {a b c}} {lremove {a b c} 1} {lremove {a b c} 0 end} {lremove {a b c} -1 5 end+3} {lremove {a b c} 1 1 0x1} {lremove {a b c} x} {lremove "a \{" 0} {lremove {a  b	c}} {lremove [lseq 5] 1 end-1}} {c $s}
foreach c {{lrepeat 50000000000 a} {lrepeat x a} {string repeat a x} {interp recursionlimit {} x} {after x} {interp limit {} commands -value x} {string repeat a 5000000000000}} {if {$tcl_version>=9 && [string match *00000* $c]} continue;catch $c m; puts "$m $errorCode"}
