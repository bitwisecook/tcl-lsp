namespace eval a::b {}
rename incr a::b::plus
proc ::a::p {} {
    set n 9223372036854775807
    set d 1
    puts "value=[b::plus n $d]"
}
a::p
