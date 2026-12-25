# #3363: TclVM: `yield` in a `dict for` or `dict with` body with an `if` fails with "C stack busy"
proc p {} {set d {k 1}; dict for {k v} $d {if {$v} {yield 1}}; return done}
puts [catch {coroutine c p} m]:$m
puts [c]
