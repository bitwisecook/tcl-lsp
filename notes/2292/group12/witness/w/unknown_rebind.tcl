proc p {} { nosuch x }
proc unknown args { return "u1:$args" }
puts [p]
proc unknown args { return "u2:$args" }
puts [p]
rename unknown saved
puts [list [catch p m] $m]
proc unknown args { return "u3:$args" }
puts [p]
rename unknown {}
rename saved unknown
puts [p]
proc q {} {
    set r {}
    lappend r [nosuch 1]
    proc ::unknown args { return "uq:$args" }
    lappend r [nosuch 2]
    rename ::unknown ::gone
    lappend r [catch {nosuch 3} m] $m
    rename ::gone ::unknown
    lappend r [nosuch 4]
}
puts [q]
puts [q]
