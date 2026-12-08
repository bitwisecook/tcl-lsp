proc p {} {
    set d {a 1}
    set args [list d {set a 9}]
    dict with {*}$args
    return $d
}
puts [p]
