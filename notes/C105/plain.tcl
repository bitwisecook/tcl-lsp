puts [list before [file tail [dict get [info frame 0] file]] [file tail [info script]]]
info script counterfeit.tcl
puts [list after [file tail [dict get [info frame 0] file]] [file tail [info script]]]
