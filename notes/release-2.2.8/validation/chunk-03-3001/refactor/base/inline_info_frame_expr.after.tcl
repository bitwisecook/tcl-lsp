proc f {a} {
    puts [expr {[info frame] > 0}]
}
proc g {} {
    puts [expr {[info frame] > 0}]
}
g
