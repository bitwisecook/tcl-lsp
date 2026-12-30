proc p {} {
    set r {}
    foreach o {1 2} {
        for {set i 0} {$i < 3} {incr i; continue} {lappend r $o$i}
        lappend r end
    }
    return $r
}
puts [catch p r]:$r
