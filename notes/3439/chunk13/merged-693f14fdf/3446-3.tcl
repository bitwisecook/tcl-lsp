proc p {} {
    set v abc
    set t 0
    foreach q [expr {[string length $v] + 1}] {incr t}
    set v 5
    puts $v$t
}
p
