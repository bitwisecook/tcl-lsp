proc f {a} {
    if {1 > 0} {puts pos} else {puts neg}
}
proc g {} {
    f 1
}
g
