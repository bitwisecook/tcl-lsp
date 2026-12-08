set gx G
puts F:[catch {upvar 0 gx gx} m]:$m
namespace eval ::ns {set z nsz}
puts G:[catch {namespace eval ::ns {upvar 0 z z}} m]:$m
proc ps {} {set a 1; upvar 0 a a}
puts H:[catch ps m]:$m
proc pu {} {upvar 1 gx gx}
puts K:[catch pu m]:$m
