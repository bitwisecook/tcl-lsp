proc g {} {
    set x 1
    puts [expr 1 + {[info level]} + 2]
    puts $x
}
g
