proc show {} {
    set d {a 1}
    dict with d {puts $a}
    return $d
}
puts [show]
