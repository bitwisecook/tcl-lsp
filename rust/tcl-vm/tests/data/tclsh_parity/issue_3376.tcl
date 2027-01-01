# #3376: TclVM: a backslash escape after a bare `$` is not decoded
proc id x {set x}
proc e {} {id $\{a}
proc f {} {id [id $\"a]}
puts [catch e m]:$m
puts [catch f m]:$m
