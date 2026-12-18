proc f {a} {
    puts [expr 1 + {[info level]} + 2]
}
proc g {} {
    puts [expr 1 + {[info level]} + 2]
}
g
