proc ::apply#0 {x} {
    set unused [::consumer $x]
    return ok
}
proc ::consumer {x} {return $x}
if {[llength [info commands apply]]} {apply {{} {list static}}}
puts [::apply#0 [lindex $argv 0]]
