proc main {} {set a [label abc]; return 1}
proc runner {} {main}
rename runner early
puts [catch {early} r]
puts $r
proc label {x} {return [string length $x]}
puts [early]
