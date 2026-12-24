proc p {} {
    set v abc
    set t 0
    for {set i 0} {$i < 2} {incr i [expr {[string length $v]}]} {}
    set v 5
    puts $v$t
}
p
