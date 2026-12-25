# A failed read of an `env` element drops a stale one in 9.0 alone, and leaves
# an undefined element's traces.
proc foo args {puts "foo $args"}
trace add variable ::env(nyet) {read write unset} foo
puts [info exists ::env(nyet)]
puts [trace info variable ::env(nyet)]
puts [catch {set ::env(nyet)} m]$m
puts [trace info variable ::env(nyet)]
set ::env(nyet) 1
puts [trace info variable ::env(nyet)]
interp create c; c eval {unset env(nyet)}
puts [info exists ::env(nyet)]
puts [trace info variable ::env(nyet)]
puts [array names env nyet]
set ::env(nyet) 2
puts [catch {c eval {unset env(nyet)}} m]$m
puts [catch {set ::env(nyet)} m]$m
puts [trace info variable ::env(nyet)]
