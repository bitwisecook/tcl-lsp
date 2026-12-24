proc p {} {
    set v abc
    set t 0
    append t [expr {[string length $v]}]
    set v 5
    puts $v$t
}
p
