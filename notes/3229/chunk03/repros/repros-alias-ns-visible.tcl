namespace eval ns {}
rename incr ns::plus
proc ::ns::p {} {
    set n 9223372036854775807
    set d 1
    puts "value=[plus n $d]"
    puts $n
}
ns::p
