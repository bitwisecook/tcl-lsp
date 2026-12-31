# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
namespace eval nn {proc f {args} {return 1}; proc s {n} {upvar 1 $n v; set v 2}}
set c [lindex $argv 0]
set s [list namespace eval :: [list time [list nn::f $c]]]
for {set q 0} {$q<2} {incr q} $s
catch {puts "R2 $d"} e; #2
