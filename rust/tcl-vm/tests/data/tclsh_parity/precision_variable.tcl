# `tcl_precision` holds the precision doubles print at, up to 8.6.
proc say c {puts "$c: [catch {uplevel #0 $c} m] $m"}
set three 3.0
say {info exists tcl_precision}
say {set tcl_precision}
if {[package vcompare [info tclversion] 9.0] >= 0} {
    say {set tcl_precision 5}
    say {expr {1/$::three}}
    exit
}
say {info globals tcl_prec*}
foreach p {5 17 1 0 18 -1 x "" 010 " 6" 0x8 1.0} {
    say [list set tcl_precision $p]
    say {set tcl_precision}
    say {expr {1/$::three}}
}
say {set tcl_precision 4}
say {unset tcl_precision}
say {info exists tcl_precision}
say {expr {1/$::three}}
proc p {} {global tcl_precision; set tcl_precision 7; expr {1/$::three}}
say p
proc q {} {upvar #0 tcl_precision x; set x 8; list $x [expr {1/$::three}]}
say q
proc r {} {set ::tcl_precision 9; list $::tcl_precision [expr {1/$::three}]}
say r
proc s {} {set tcl_precision 3; expr {1/$::three}}
say s
say {incr tcl_precision}
say {append tcl_precision 7}
say {set tcl_precision 6; interp create k; list [k eval {expr {1/[set ::three 3.0]}}] [expr {1/$::three}]}
say {k eval {set tcl_precision}}
say {k eval {set tcl_precision 11}}
say {expr {1/$::three}}
say {interp create -safe z; z eval {set tcl_precision}}
say {z eval {set tcl_precision 3}}
say {trace info variable tcl_precision}
proc t args {puts "t $args $::tcl_precision"}
say {trace add variable tcl_precision {read write} t}
say {set tcl_precision 12}
say {set tcl_precision x}
if {[info commands coroutine] ne ""} {
    say {coroutine c apply {{} {set ::tcl_precision 5; yield [expr {1/$::three}]; expr {1/$::three}}}}
    say {expr {1/$::three}}
    say {set tcl_precision 10; c}
}
