### var-obj
oo::class create C {method lv {} {upvar 1 k k; return [info exists k]}}
proc f {o n} {if {$n == 0} {return [$o lv]}; set k 1; return [f $o [expr {$n-1}]]}
puts [f [C new] 3]
### var-obj-stmt
oo::class create C {method lv {v} {upvar 1 $v k; if {[info exists k]} {puts has} else {puts none}}}
proc f {o n} {$o lv k; if {$n == 0} {return done}; set k 1; return [f $o [expr {$n-1}]]}
puts [f [C new] 3]
### named-stmt
oo::class create C {method lv {v} {upvar 1 $v k; if {[info exists k]} {puts has} else {puts none}}}
C create c
proc f {n} {c lv k; if {$n == 0} {return done}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### hex-foreach
proc p {} {foreach e {a\x20b} {puts [string length $e]}}
p
### hex-foreach2
proc p {} {foreach e {a\x20b} {lappend r $e}; return $r}
puts [string length [p]]
### hex-lindex
proc p {} {return [string length [lindex {a\x20b c} 0]]}
puts [p]
### hex-llength
proc p {} {set l {a\x20b c}; return [llength $l][string length [lindex $l 0]]}
puts [p]
### hex-regexp
proc p {} {return [regexp {^\x61b$} ab]}
puts [p]
### hex-in
proc p {} {set l {a\x20b c}; return [expr {[lsearch -exact $l "a b"] >= 0}]}
puts [p]
