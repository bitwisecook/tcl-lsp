proc f {a} {
    puts [expr {[info} {level]}]
}
proc g {} {
    f 1
}
g
