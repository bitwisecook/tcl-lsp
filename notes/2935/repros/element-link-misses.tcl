set arr(present) 1
proc probe {} {
    upvar #0 arr(absent) missing arr(present) existing
    foreach name {missing existing missing(nested) existing(nested)} {
        set ::errorCode NONE
        set status [catch {set $name} result]
        puts [list $name $status $result $::errorCode]
    }
}
probe
