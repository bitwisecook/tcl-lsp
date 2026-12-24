### p1
proc p {l} {while {[llength $l]} {set k 9; break}; return $l}
puts [p kept]
### p2
proc id {x} {return $x}
puts [id 7][list {[id 9]}]
### p3
proc p {x} {set r [string length abc]; if {$r == 3} {return $x}; set x 5; return $x$r}
puts [p 5]
### p4
proc p {x} {unset x; if {[catch {set x} m]} {return $m}; set x 5; return $x}
puts [p 5]
### p5
proc p {x} {set r [string length abc]; unset x; puts [catch {puts $x} m]$m; set x 5; return $x$r}
puts [p 5]
