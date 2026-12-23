rename incr plus
proc incr {x} {return sh}
proc p {v} {
    set n 41
    puts [incr $v]
}
p n
