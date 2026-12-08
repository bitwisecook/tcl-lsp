proc p {} {
    set i x
    set arr(x) {a 1}
    dict with arr($i) {puts $a}
    return $arr(x)
}
puts [p]
