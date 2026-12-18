proc g {} {
    set x 1
    puts [eval {info level}]
    puts $x
}
g
