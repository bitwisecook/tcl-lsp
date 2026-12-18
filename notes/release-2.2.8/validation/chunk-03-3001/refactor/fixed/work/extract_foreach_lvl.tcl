proc g {} {
    set x 1
    foreach i 1 {puts [info level]}
    puts $x
}
g
