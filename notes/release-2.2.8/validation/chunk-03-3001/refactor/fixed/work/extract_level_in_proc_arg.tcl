proc g {} {
    set x 1
    puts [list [info level] [info level 0]]
    puts $x
}
g
