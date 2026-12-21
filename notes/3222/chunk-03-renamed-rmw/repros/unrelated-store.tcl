namespace eval ns {}
rename incr ns::plus
proc ::ns::p {} {
    set unused 33
    set n 41
    puts [plus n]
    puts $n
}
ns::p
