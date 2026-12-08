proc p {s} {
    set d {a 1}; dict set d b 2; dict with d {puts "$a $b"}
}
p {set d {b 2}}
