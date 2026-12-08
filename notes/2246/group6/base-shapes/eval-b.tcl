proc p {s} {
    set d {a 1}; eval $s; dict with d {puts $b}
}
p {set d {b 2}}
