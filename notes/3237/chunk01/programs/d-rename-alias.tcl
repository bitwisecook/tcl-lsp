rename incr plus
interp alias {} add {} plus
proc p {} {
    set n 41
    add n
    puts $n
}
p
