proc g {} {
    set x 1
    puts [dict create a [info level]]
    puts $x
}
g
