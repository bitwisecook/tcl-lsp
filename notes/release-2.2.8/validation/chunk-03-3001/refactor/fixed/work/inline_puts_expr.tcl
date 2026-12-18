proc f {a} {
    puts [expr {2 * 3}]
}
proc g {} {
    f 1
}
g
