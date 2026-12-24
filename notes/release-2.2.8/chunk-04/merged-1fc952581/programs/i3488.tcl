### i3488
proc f {n} {return [f [expr {$n+1}]]}
puts [catch {f 1}]
