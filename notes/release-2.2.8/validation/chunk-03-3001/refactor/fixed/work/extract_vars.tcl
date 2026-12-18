proc g {} {
    set x 1
    puts [lsort [info vars]]
    puts $x
}
g
