# #3395: TclVM: `${a($i)}` substitutes the index
proc b {} {set i b; set a(b) 3; set r ${a($i)}}
puts [catch b m]:$m
proc b {} {set i b; set a(b) 3; string length ${a($i)}}
puts [catch b m]:$m
proc b {} {set i b; set a(b) 3; set {a($i)} 7; list ${a($i)} $a($i)}
puts [catch b m]:$m
