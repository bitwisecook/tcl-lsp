proc g {} {
    set x 1
    puts [expr 0 + {[info level]}]
    puts $x
}
g
