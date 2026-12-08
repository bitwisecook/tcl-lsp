proc p {} {
    set name d
    set d {k v}
    dict with $name {puts $k}
    return [set $name]
}
puts [p]
