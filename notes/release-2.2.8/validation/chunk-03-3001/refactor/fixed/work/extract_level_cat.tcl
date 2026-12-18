proc g {} {
    set x 1
    puts [string cat [info level]]
    puts $x
}
g
