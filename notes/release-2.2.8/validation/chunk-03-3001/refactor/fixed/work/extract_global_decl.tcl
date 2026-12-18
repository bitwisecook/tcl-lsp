proc g {} {
    set x 1
    global gg; puts [info exists gg]
    puts $x
}
g
