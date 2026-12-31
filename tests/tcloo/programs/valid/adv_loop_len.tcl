oo::class create C {variable l; method r {} {set l {a b c}; for {set i 0} {$i < [llength $l]} {incr i} {puts [lindex $l $i]; my cut}}; method cut {} {set l [lrange $l 0 end-1]}}
[C new] r
