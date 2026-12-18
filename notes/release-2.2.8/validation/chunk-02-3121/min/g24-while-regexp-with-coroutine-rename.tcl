proc regexDemo {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g1
        break
    }
}
proc gen {} {yield 1}
coroutine c1 gen
rename c1 {}
regexDemo aaa
