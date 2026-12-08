proc p {} {
    set d {a 1 b 2}
    dict update d a x b y {incr x; set y q}
    return $d
}
puts [p]
