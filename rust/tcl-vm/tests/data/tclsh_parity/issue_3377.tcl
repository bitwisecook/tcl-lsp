# #3377: TclVM: a word made of `[…]` and another substitution is split wrongly
proc id x {set x}
proc a {} {set r [[id string][id {}] length abc]}
proc c {} {set {o p} v; list [catch {id [id x]${o p}} m] $m}
puts [catch a m]:$m
puts [catch c m]:$m
