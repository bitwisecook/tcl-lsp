# `tcl_precision` is a traced global shared by every interpreter through 8.6, and
# an ordinary variable from 9.0 (#3011).
set two 2.0
proc t {s} {set r [catch {uplevel #0 $s} m]; puts [list $s $r $m]}
t {info exists tcl_precision}
t {set tcl_precision}
t {info globals tcl_prec*}
t {set tcl_precision 6}
t {set x [expr {1.0/3}]}
t {set tcl_precision 18}
t {set tcl_precision}
t {set tcl_precision abc}
t {incr tcl_precision}
t {set tcl_precision}
t {expr {$two/3}}
t {unset tcl_precision}
t {expr {$two/3}}
t {set tcl_precision}
t {set tcl_precision 0}
t {set tcl_precision 017}
t {expr {$two/3}}
t {set tcl_precision { 5}}
t {expr {$two/3}}
t {upvar #0 tcl_precision pp; set pp 3}
t {expr {$two/3}}
t {set pp}
t {interp create a; a eval {set two 2.0; expr {$two/3}}}
t {a eval {set tcl_precision}}
t {a eval {set tcl_precision 9}}
t {set tcl_precision}
t {expr {$two/3}}
t {interp create -safe b; b eval {set tcl_precision}}
t {b eval {set tcl_precision 4}}
t {b eval {set tcl_precision}}
t {trace variable tcl_precision w {puts TR ;#}; set tcl_precision 5}
t {proc p {} {global tcl_precision two; set tcl_precision 7; list $tcl_precision [expr {$two/3}]}; p}
t {trace info variable tcl_precision}
t {namespace eval q {set tcl_precision 4}; expr {$two/3}}
t {foreach tcl_precision {3 4} {}}
t {set tcl_precision(a) 1}
t {append tcl_precision 1}
t {set tcl_precision}
