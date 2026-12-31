proc f {} {puts [info frame]:[info frame -1]}
proc p {} {switch a {a {f}}}
p
proc made {} [string map {X f} { X }]
made
proc c {} {f; yield; f}
coroutine cc c
cc
