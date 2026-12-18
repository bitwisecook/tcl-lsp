proc f {a} {
    puts [lindex [list [info level]] 0]
}
proc g {} {
    f 1
}
g
