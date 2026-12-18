proc g {} {
    set x 1
    puts [info level -1]
    puts $x
}
g
