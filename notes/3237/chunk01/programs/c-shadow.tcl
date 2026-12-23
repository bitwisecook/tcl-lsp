rename incr plus
proc incr {v} {puts shadow}
proc p {} {
    set n 41
    incr n
    puts $n
}
p
