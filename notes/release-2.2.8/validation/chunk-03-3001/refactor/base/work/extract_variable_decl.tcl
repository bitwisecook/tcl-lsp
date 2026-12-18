proc g {} {
    set x 1
    variable vv; puts [info exists vv]
    puts $x
}
g
