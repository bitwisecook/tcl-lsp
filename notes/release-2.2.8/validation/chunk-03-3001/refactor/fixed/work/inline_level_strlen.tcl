proc f {a} {
    puts [expr {[string length [info level]]}]
}
proc g {} {
    f 1
}
g
