proc f {a} {
    if {[expr {[info level]}] > 0} {puts yes}
}
proc g {} {
    f 1
}
g
