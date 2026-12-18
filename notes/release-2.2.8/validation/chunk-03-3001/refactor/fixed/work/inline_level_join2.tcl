proc f {a} {
    puts [expr 0 + {[info level]}]
}
proc g {} {
    f 1
}
g
