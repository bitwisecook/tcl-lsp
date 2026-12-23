interp alias {} plus {} incr
proc p {v} {
    set n 41
    puts [plus $v]
}
p n
