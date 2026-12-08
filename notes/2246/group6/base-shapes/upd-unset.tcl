proc p {s} {
    set d {a 1}; dict unset d a; dict update d a v {puts $v}
}
p {set d {b 2}}
