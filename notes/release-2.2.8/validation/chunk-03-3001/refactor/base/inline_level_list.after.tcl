proc f {a} {
    puts [lindex [list [info level]] 0]
}
proc g {} {
    puts [lindex [list [info level]] 0]
}
g
