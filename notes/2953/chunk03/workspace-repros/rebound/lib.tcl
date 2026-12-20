rename ::set ::original_set
proc ::set {name args} {
    if {[llength $args] == 1} {puts [lindex $args 0]}
    uplevel 1 [linsert $args 0 ::original_set $name]
}
proc peek {} {upvar 1 s v; puts $v}
