rename incr plus
set x 1
set n 41
if {$x} {set y [plus n]; puts $n}
catch {set k 41; if {[plus k]} {puts $k}}
p 0
p 1
