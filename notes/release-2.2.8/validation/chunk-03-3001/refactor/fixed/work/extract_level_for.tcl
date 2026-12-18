proc g {} {
    set x 1
    for {set i [info level]} {$i < 3} {incr i} {puts $i}
    puts $x
}
g
