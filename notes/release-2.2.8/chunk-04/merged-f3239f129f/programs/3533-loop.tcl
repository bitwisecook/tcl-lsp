proc p {} {
    set d [gets stdin]
    set len [string length $d]
    for {set n 0} {($n + 64) <= $len} {} {MD4Hash t [string range $d $n [incr n 64]]}
    puts [expr {$n + 1}]
}
