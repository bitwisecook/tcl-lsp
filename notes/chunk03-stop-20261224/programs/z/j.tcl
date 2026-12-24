proc p {} {
    set c {incr i; set r {}; foreach q {1 2} {append r $q}; return $r$i}
    set i 0
    eval $c
}
puts [p]
