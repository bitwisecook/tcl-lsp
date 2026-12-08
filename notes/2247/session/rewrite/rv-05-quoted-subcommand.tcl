proc p {} {
    set d {a 1}
    dict "with" d {puts $a}
    return $d
}
puts [p]
