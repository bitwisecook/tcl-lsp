proc regexDemo {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g2
        break
    }
}
set i [interp create]
interp alias $i add {} ::regexDemo
regexDemo aaa
