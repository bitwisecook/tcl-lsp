namespace eval ns {}
rename incr ns::plus
proc ::ns::p {key} {
    set n(a) 41
    puts [plus n($key)]
    puts $n(a)
}
ns::p a
