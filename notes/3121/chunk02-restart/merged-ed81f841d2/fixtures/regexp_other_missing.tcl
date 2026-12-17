proc p {line} {
    while {[regexp {(a)} $line -> start]} {
        puts [list $start $other]
        break
    }
}
p abc
