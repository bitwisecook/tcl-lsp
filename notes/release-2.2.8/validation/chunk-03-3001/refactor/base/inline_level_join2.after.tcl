proc f {a} {
    puts [expr 0 + {[info level]}]
}
proc g {} {
    puts [expr 0 + {[info level]}]
}
g
