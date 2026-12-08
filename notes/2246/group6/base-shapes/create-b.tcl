proc p {s} {
    set d [dict create a 1]; dict with d {puts $b}
}
p {set d {b 2}}
