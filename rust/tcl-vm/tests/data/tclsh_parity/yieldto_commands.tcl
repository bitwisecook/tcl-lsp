# `yieldto` runs its command where the coroutine was resumed, and takes every resume value.
proc show {} {puts $::errorInfo; puts --}
coroutine c apply {{} {set r [yieldto list a b]; puts "got <$r>"; set r [yieldto set ::v 5]; puts "got <$r>"; set r [yield 9]; puts "y <$r>"; catch {yieldto} m; puts $m; yieldto return -level 0 ok; error end}}
puts [c 1 2 3]; puts [c]; puts [catch {c 1 2} m]$m; puts [c]; puts [catch {c x y} m]$m; puts $errorInfo; puts --
proc p {} {set loc 7; coroutine d apply {{} {yieldto set loc; yieldto incr loc; puts [info level]; yieldto nosuch q}}; puts [d]; catch {d} m; puts $m; show}
p
puts [info commands d]; catch {d} m; puts $m
puts [catch {coroutine e2 apply {{} {yieldto error boom}}} m]$m; show
