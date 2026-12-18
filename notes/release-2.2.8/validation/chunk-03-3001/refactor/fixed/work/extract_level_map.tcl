proc g {} {
    set x 1
    puts [string map [list x [info level]] x]
    puts $x
}
g
