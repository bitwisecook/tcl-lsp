proc f {a} {
    for {set i [info level]} {$i < 3} {incr i} {puts $i}
}
proc g {} {
    f 1
}
g
