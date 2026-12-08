proc p {} {
    set name d
    set d {k v}
    ::tcl::dict::with $name {puts $k}
    return [set $name]
}
puts [p]
