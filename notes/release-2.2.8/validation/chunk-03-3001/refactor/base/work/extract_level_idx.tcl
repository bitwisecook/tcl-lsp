proc g {} {
    set x 1
    puts [lindex {a b c} [info level]]
    puts $x
}
g
