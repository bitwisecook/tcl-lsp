proc g {} {
    set x 1
    puts [file tail [info script]]
    puts $x
}
g
