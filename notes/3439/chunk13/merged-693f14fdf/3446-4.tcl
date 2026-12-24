proc p {} {
    set v abc
    set t 0
    foreach q [list [expr {[string length $v]}]] {incr t}
    set v 5
    puts $v$t
}
p
