proc p {s} {
    set d {}; dict set d a 1; dict update d a v {puts $v}
}
p {set d {b 2}}
