interp alias {} plus {} incr n
proc p {} {
    set n 41
    puts [plus]
    puts $n
}
p
