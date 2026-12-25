# #3485: TclVM on Tcl 8.4: `NaN` is not read as a number in expressions
foreach e {{"NaN" || 2} {$x && 0} {$x + 1} {-$x} {+$x} {abs($x)} {$x ? 1 : 2} {!$x} {$x == $x} {$x < 1} {int($x)} {double($x)} {$x * 0} {1 - $x} {sqrt($x)} {$x} {round($x)} {$x % 2} {~$x} {pow($x,1)} {"NaN"} {NaN} {-"NaN"} {$x / 2} {$x - 1} {1.0*$x} {hypot($x,1)} {$x eq "NaN"}} {
 set x NaN
 puts "$e => [catch {expr $e} m] $m"
}
if {[catch {if {$x} {puts yes} else {puts no}} m]} {puts $m}
if {[catch {while {$x} {puts w;break}} m]} {puts $m}
if {[catch {incr x} m]} {puts $m}
proc p {x} {list [catch {expr {$x + 1}} m] $m [catch {expr {-$x}} m] $m [catch {expr {abs($x)}} m] $m [catch {expr {$x*1}} m] $m $::errorCode}
puts [p NaN]; puts [p nan]; puts [p Inf]; puts [p -NaN]
