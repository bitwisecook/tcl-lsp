namespace eval ns {}
proc ::ns::p {} {
    set n 41
    puts [rename ::incr ::ns::plus][plus n]
    puts $n
}
ns::p
