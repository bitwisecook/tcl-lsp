proc f {a} {
    puts [expr {1 + [info level]}]
}
proc g {} {
    f 1
}
g
