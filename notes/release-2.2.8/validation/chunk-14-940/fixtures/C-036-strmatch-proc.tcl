proc run {} {
    set ys {}
    foreach i {1 2 3 4 5} {
        if {$i % 2} {
            lappend ys $i
        }
    }
    puts [string match *1* $ys]
    return 1
}
puts [run]
