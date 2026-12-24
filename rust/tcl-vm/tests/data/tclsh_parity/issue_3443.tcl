# #3443: TclVM miscompile: `dict update` with commands after a `return` in its body fails with a stack underflow
set d {k 1 o 2}
proc p {} {global d; dict update d k k {set k 35; return z; set k 6}}
puts [catch p m]:$m:$d
proc p {} {global d; foreach i {1 2} {dict update d k k {incr k; return $k; set k 6}}}
puts [catch p m]:$m:$d
proc p {} {global d; dict update d k k {set k 9; return z}}
puts [catch p m]:$m:$d
