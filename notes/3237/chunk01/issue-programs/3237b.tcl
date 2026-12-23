proc p {} {
    set n 41
    add n
    puts $n
}
rename incr via
interp alias {} add {} via
p
