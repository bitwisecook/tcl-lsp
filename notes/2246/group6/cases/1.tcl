proc p {} {
    set d {a 1}
    dict unset d a
    dict with d {puts $a}
}
p
