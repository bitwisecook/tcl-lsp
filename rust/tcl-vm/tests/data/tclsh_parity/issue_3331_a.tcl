# #3331: TclVM miscompile: `dict with` and `dict update` lose the write-back when the body stops early
proc boom {} {error x}
proc p {} {upvar #0 d d; dict with d {set k 15; boom; set k 6}}
set d {k 1}; catch p; puts $d
