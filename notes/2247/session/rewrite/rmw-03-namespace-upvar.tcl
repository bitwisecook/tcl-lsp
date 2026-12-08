namespace eval ns { variable v 7 }
proc p {} {
    namespace upvar ::ns v local
    incr local
    return $local
}
puts [p]
puts $::ns::v
