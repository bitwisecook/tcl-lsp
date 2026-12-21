namespace eval ::outer::ns {}
rename incr ::outer::ns::plus
proc ::outer::p {} {
    set n 9223372036854775807
    set d 1
    ns::plus n $d
    puts $n
}
outer::p
