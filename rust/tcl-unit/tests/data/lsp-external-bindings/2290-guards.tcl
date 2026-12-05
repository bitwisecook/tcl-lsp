proc measure {use_min use_max use_other args} {
    if {$use_min} {set min 1}
    if {$use_max} {set max 1}
    if {$use_other} {set other 1}
    if {[llength $args]} {set data [lindex $args 0]}
    set use_default [expr {![info exists data]}]
    set mode {}
    if {$use_default} {
        set data {}
        set mode default
    }
    if {[info exists min] || [info exists max]} {
        if {[info exists min]} {
            set type min
        } elseif {[info exists max]} {
            set type max
        }
        return [list $data $type]
    }
    return $data
}
