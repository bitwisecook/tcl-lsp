# #3379: TclVM: `return -code break` in a substitution inside a word does not end the procedure
proc b {} {set r {}; lappend r x[if 1 {return -code break x}]y}
puts [catch b r]:$r
