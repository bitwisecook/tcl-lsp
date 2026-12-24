proc p {} {
    set v abc
    set t 0
    incr t [expr {$v eq "abc"}]
    set v 5
    puts $v$t
}
p
