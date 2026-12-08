proc p {} {
    set n 3
    set d [list n $n]
    puts [expr {$n + 1}]
    dict with d {incr n}
    puts [expr {$n + 1}]
    puts $d
}
p
