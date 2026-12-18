proc f {a} {
    if {[info level] > 1} {puts deep}
}
proc g {} {
    f 1
}
g
