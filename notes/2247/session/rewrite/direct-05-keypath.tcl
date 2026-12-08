proc p {} {
    set d {outer {a 1 b 2}}
    ::tcl::dict::with d outer {incr a; set b z}
    return $d
}
puts [p]
