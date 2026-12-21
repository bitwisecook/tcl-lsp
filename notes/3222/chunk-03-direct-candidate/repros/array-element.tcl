rename incr plus
proc p {} {
    set n(a) 9223372036854775807
    set d 1
    plus n(a) $d
    puts $n(a)
}
p
