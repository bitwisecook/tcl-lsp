proc selectData {provided} {
    if {$provided} {set data payload}
    set vectors [expr {![info exists data]}]
    if {$vectors} {set data {}}
    return $data
}
proc overwrittenFlag {} {
    set vectors [expr {![info exists data]}]
    set vectors 0
    if {$vectors} {set data {}}
    return $data
}
proc removedData {} {
    set data payload
    set vectors [expr {![info exists data]}]
    unset data
    if {$vectors} {set data {}}
    return $data
}
proc exhaustiveType {useMin useMax} {
    if {$useMin} {set min 1}
    if {$useMax} {set max 1}
    if {[info exists min] || [info exists max]} {
        if {[info exists min]} {
            set type min
        } elseif {[info exists max]} {
            set type max
        }
        return $type
    }
    return none
}
proc incompleteType {} {
    set max 1
    if {[info exists min] || [info exists max]} {
        if {[info exists min]} {
            set type min
        }
        return $type
    }
}
proc unrelatedType {} {
    set unrelated 1
    if {[info exists min] || [info exists unrelated]} {
        if {[info exists min]} {
            set type min
        } elseif {[info exists max]} {
            set type max
        }
        return $type
    }
}
foreach script {{selectData 0} {selectData 1} overwrittenFlag removedData {exhaustiveType 0 0} {exhaustiveType 1 0} {exhaustiveType 0 1} {exhaustiveType 1 1} incompleteType unrelatedType} {
    set rc [catch $script result]
    puts [list $script $rc $result]
}
