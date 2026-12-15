proc ::wrapper {x} {
    set unused [::consumer $x]
    return ok
}
proc ::consumer {x} {return $x}
if {[llength [info commands apply]]} {apply {{} {list static}}}
puts [::wrapper [lindex $argv 0]]
