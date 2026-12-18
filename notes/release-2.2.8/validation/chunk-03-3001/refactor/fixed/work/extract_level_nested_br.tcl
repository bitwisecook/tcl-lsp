proc g {} {
    set x 1
    puts [string length [string cat [info level] x]]
    puts $x
}
g
