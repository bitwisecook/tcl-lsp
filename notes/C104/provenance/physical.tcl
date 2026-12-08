set before [info frame 0]
puts [list before [dict get $before type] [file tail [dict get $before file]] [file tail [info script]]]
info script counterfeit.tcl
set after [info frame 0]
puts [list after [dict get $after type] [file tail [dict get $after file]] [info script]]
proc eagerProc {} {return [info frame 0]}
oo::class create C104 {method test {} {return [info frame 0]}}
oo::class create C104Dynamic {}
set body {return [info frame 0]}
oo::define C104Dynamic method test {} $body
foreach {label result} [list proc [eagerProc] oo [[C104 new] test] dynamic [[C104Dynamic new] test]] {
    set path {}
    if {[dict exists $result file]} { set path [file tail [dict get $result file]] }
    puts [list $label [dict get $result type] $path [dict get $result line]]
}
error witness
