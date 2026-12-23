rename incr plus
proc incr {v} {return shadow}
proc p {} {
    set n 41
    puts [incr n]
    puts $n
}
p
