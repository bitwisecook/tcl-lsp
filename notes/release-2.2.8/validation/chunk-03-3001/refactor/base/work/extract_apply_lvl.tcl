proc g {} {
    set x 1
    puts [apply {{} {info level}}]
    puts $x
}
g
