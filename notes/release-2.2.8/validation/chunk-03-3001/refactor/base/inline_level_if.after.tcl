proc f {a} {
    if {[info level] > 1} {puts deep}
}
proc g {} {
    if {[info level] > 1} {puts deep}
}
g
