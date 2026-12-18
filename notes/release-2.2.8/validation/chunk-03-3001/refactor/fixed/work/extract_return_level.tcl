proc g {} {
    set x 1
    return -level 0 [info level]
    puts $x
}
g
