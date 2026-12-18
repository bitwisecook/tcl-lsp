proc f {a} {
    puts [expr {1 + [info level]}]
}
proc g {} {
    puts [expr {1 + [info level]}]
}
g
