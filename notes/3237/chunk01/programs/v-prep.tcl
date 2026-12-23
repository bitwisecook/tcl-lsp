interp alias {} plus {} incr
proc p {} {
    set n 41
    set w n
    puts [plus $w]
}
p
