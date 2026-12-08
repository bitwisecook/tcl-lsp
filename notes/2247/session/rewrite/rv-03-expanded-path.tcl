proc p {} {
    set path b
    set d {b {c 1}}
    dict with d {*}$path {puts $c}
    return $d
}
puts [p]
