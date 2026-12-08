proc inside_loop {} {
    set seen {}
    for {set i 1} {$i < 5} {incr i} {
        if {$i == 2} {list [continue]}
        if {$i == 4} {list [break]}
        lappend seen $i
    }
    return $seen
}
puts [inside_loop]
