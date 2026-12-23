rename incr plus
proc p {} {
    set n 41
    add n
    puts $n
}
interp alias {} add {} plus
p
