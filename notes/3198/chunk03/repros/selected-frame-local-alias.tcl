namespace eval room {
    interp alias {} ::room::tc {} ::tailcall
    proc q {} {::t}
}
proc t {} {uplevel 1 {return [tc ::uplevel 1 {puts $n}]}}
proc r {} {room::q}
proc s {} {set n 5; r; set n 2; return $n}
puts [s]
