proc f {a} {
    if {$a > 0} {puts pos} else {puts neg}
}
proc g {} {
    f 1
}
g
