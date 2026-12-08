set x 1.5
set ::errorCode NONE
puts [list [catch {incr n $x} r] $r $::errorCode [info exists n]]
set ::errorCode NONE
puts [list [catch {incr m 1} r] $r $::errorCode [info exists m]]
set ::errorCode NONE
puts [list [catch {incr k abc} r] $r $::errorCode [info exists k]]
proc p {} { set y 2.5; list [catch {incr q $y} r] $r $::errorCode [info exists q] }
set ::errorCode NONE
puts [p]
