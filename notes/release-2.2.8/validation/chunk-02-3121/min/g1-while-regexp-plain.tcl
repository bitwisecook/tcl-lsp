proc p {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g1
        break
    }
}
p aaa
