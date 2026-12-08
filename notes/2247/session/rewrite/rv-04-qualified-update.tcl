proc p {} {
    set d {k 1}
    ::tcl::dict::update d k v {incr v}
    return $d
}
puts [p]
