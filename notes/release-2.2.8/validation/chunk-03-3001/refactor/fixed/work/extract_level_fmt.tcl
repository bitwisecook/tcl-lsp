proc g {} {
    set x 1
    puts [format %d [info level]]
    puts $x
}
g
