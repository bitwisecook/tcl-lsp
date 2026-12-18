proc f {a} {
    if {$a > 0} {puts pos} else {puts neg}
}
proc g {} {
    if {1 > 0} {puts pos} else {puts neg}
}
g
