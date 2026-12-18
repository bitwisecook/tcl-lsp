proc f {a} {
    puts [expr {[info frame] > 0}]
}
proc g {} {
    f 1
}
g
