proc g {} {
    set x 1
    puts [info exists x]
    puts $x
}
g
