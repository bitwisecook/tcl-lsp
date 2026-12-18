proc p {s} {
    set start 0
    if {[regexp -indices -start $start -- {(a)} $s m g1]} {
        puts $g1
    }
}
p aaa
