proc f {a c} {set b $nope; if {$c} {puts $b}; return ok}
puts [catch {f 0 0} m]$m
