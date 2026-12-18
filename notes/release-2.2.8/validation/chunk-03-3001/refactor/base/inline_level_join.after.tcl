proc f {a} {
    puts [expr {[info} {level]}]
}
proc g {} {
    puts [expr {[info} {level]}]
}
g
