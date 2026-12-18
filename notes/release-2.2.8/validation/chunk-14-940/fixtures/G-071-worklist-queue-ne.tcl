set q {1 2 3}
set n 0
while {[llength $q]} {
    set q [lrange $q 1 end]
    if {[llength $q] == 1 && [incr n] < 3} {lappend q 9}
}
puts ok
