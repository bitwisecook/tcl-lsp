proc regexDemo {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g1
        break
    }
}
set t 1
trace add variable t write list
regexDemo aaa
