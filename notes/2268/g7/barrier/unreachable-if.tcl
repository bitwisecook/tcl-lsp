for {set i 0} {$i < 3} {incr i} {
    set v [foo]
    if {[info exists count($v)]} {
        incr count($v)
    } else {
        set count($v) 1
    }
}
return
for {set i 0} {$i < 3} {incr i} {
    set v [foo]
    if {[info exists count($v)]} {
        incr count($v)
    } else {
        set count($v) 1
    }
}
