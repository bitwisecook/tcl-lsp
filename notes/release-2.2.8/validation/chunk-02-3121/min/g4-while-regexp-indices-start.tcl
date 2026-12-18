proc p {s} {
    set start 0
    while {[regexp -indices -start $start -- {(a)} $s m g1]} {
        puts $g1
        break
    }
}
p aaa
