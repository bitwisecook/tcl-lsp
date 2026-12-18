proc g {} {
    set x 1
    puts [lindex [list [info level]] 0]
    puts $x
}
g
