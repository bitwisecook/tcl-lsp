proc g {} {
    set x 1
    puts [namespace current]
    puts $x
}
g
