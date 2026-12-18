proc g {} {
    set x 1
    set l [list [info level]]; puts $l
    puts $x
}
g
