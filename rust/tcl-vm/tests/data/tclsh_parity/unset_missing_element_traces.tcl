# Unsetting an element runs traces only where the array holds the element, if
# only for the element's own traces.
proc foo args {puts "foo $args"}
array set a {x 1}; trace add variable a unset foo
trace add variable a(u) unset foo
puts [catch {unset a(u)} m]$m
puts [catch {unset a(u)} m]$m
trace add variable a(w) write foo
puts [catch {unset a(w)} m]$m
puts [catch {unset a(w)} m]$m
catch {unset -nocomplain a(z)}
proc q {} {array set l {x 1}; trace add variable l unset foo; puts [catch {unset l(nope)} m]$m; catch {unset l(x) l(y)} m; puts $m}; q
array unset a nope*
