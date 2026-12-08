proc p {s} {
    set d {a 1}; dict unset d a; dict with d {puts $a}
}
p {set d {b 2}}
