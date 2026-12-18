set n a
puts [list ${n}(z)]
puts [list $n\(z)]
set r ${n}(z); puts $r
puts [list x${n}(z)]
puts [list "${n}(z)"]
puts [list ${n}]
array set a {z 1}
puts [list $a(z)]
puts [list ${a(z)}]
set k z
puts [list $a($k)]
puts [catch {list $n(z)x} m]/$m
puts [catch {list $n(z)} m]/$m
proc p {} {set n b; array set b {q 2}; return [list ${n}(q) $b(q) $n\(q)]}
puts [p]
puts [catch {string length $n(z)} m]/$m
proc q {} {set n b; return [catch {string length $n(q)} m]/$m}
puts [q]
