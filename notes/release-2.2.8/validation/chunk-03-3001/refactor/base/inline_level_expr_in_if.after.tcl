proc f {a} {
    if {[expr {[info level]}] > 0} {puts yes}
}
proc g {} {
    if {[expr {[info level]}] > 0} {puts yes}
}
g
