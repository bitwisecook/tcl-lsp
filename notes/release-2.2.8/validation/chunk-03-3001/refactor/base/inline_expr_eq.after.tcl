proc f {a} {
    puts [expr {[info level] == 2}]
}
proc g {} {
    puts [expr {[info level] == 2}]
}
g
