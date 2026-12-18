proc p {ys} {
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
    return $ys
}
puts [p {}]
puts [p {a b}]
