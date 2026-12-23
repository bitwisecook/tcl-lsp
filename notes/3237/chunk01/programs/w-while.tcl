rename scan sc
proc p {} {
    set n 41
    set i 0
    while {[sc $i %d n] && $n < 3} {incr i}
    puts $n
}
p
