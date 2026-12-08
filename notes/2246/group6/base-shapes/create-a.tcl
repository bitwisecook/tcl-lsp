proc p {s} {
    set d [dict create a 1]; dict with d {puts $a}
}
p {set d {b 2}}
