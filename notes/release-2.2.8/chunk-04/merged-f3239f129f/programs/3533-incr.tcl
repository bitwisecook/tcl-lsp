proc p {} {
    set d [gets stdin]
    set n 0
    g $d [incr n 64]
    puts [expr {$n + 1}]
}
