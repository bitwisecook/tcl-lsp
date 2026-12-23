interp alias {} plus {} incr
rename plus add
proc p {} {
    set n 41
    add n
    puts $n
}
p
