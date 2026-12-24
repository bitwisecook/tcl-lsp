# #3484: TclVM: `08` and `09` as a condition are accepted or rejected in the wrong releases
puts [catch {if {"08"} {puts y} else {puts n}} m]:$m
set x 09
foreach e {{$x || 0} {$x && 0} {!"08"} {!$x} {$x ? 1 : 2} {0 || $x}} {
    puts "$e [catch {expr $e} m]:$m"
}
puts [catch {if {$x} {puts y}} m]:$m
puts [catch {while {$x} {puts y; break}} m]:$m
proc p x {if {$x || 0} {return y}; return n}
puts [catch {p 08} m]:$m
