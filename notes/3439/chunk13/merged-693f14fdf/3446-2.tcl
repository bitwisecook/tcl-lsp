proc p {} {
    set v abc
    set t 0
    incr t [expr {[string length $v] + 1}]
    set v 5
    puts $v$t
}
p
