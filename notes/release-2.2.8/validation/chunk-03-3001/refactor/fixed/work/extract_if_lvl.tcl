proc g {} {
    set x 1
    puts [if 1 {info level}]
    puts $x
}
g
