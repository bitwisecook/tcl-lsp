proc f {a} {
    puts [expr {[info level] == 2}]
}
proc g {} {
    f 1
}
g
