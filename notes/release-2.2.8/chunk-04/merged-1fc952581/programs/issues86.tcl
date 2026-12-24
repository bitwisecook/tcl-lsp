### i3479a
oo::class create C {method lv {v} {upvar 1 $v k; if {[info exists k]} {puts has} else {puts none}}}
C create c
proc f {n} {c lv k; if {$n == 0} {return done}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### i3479b
proc f {n} {if {$n == 0} {return [::tcl::info::level]}; return [f [expr {$n-1}]]}
puts [f 3]
