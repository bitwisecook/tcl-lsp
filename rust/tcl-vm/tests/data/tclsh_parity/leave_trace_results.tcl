# From 8.5 to 9.0.4, and in 9.1.0, a leave callback sees what the one before it returned.
proc T args {puts "T $args"; return t}
proc U args {puts "U $args"; return u}
proc V args {puts "V $args"; return v}
proc a {} {split 5; set x 5; expr {$x+1}; eval {set x 6}; list 1 2; b; return 9}
proc b {} {return bb}
foreach c {T U V} {trace add execution a {leavestep} $c}
a
foreach c {T U V} {trace add execution b {leave} $c; trace add execution split leave $c}
b; split 4
puts [split 4]; a
