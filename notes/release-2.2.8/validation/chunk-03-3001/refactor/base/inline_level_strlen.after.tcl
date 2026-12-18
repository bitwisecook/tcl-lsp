proc f {a} {
    puts [expr {[string length [info level]]}]
}
proc g {} {
    puts [expr {[string length [info level]]}]
}
g
