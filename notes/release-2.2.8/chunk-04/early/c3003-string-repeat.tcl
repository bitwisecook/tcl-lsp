proc p0 {} {set c [catch {string repeat ab 0} m]; list $c $m}
proc q0 {} {return [string repeat ab 0]}
proc r0 {} {set v [string repeat ab 0]; puts "<$v>"; string length $v}
puts [p0]
puts [catch {q0} m],$m
puts [catch {r0} m],$m

proc p1 {} {set c [catch {string repeat ab -1} m]; list $c $m}
proc q1 {} {return [string repeat ab -1]}
proc r1 {} {set v [string repeat ab -1]; puts "<$v>"; string length $v}
puts [p1]
puts [catch {q1} m],$m
puts [catch {r1} m],$m

proc p2 {} {set c [catch {string repeat ab 0x2} m]; list $c $m}
proc q2 {} {return [string repeat ab 0x2]}
proc r2 {} {set v [string repeat ab 0x2]; puts "<$v>"; string length $v}
puts [p2]
puts [catch {q2} m],$m
puts [catch {r2} m],$m

proc p3 {} {set c [catch {string repeat ab 010} m]; list $c $m}
proc q3 {} {return [string repeat ab 010]}
proc r3 {} {set v [string repeat ab 010]; puts "<$v>"; string length $v}
puts [p3]
puts [catch {q3} m],$m
puts [catch {r3} m],$m

proc p4 {} {set c [catch {string repeat ab " 2 "} m]; list $c $m}
proc q4 {} {return [string repeat ab " 2 "]}
proc r4 {} {set v [string repeat ab " 2 "]; puts "<$v>"; string length $v}
puts [p4]
puts [catch {q4} m],$m
puts [catch {r4} m],$m

proc p5 {} {set c [catch {string repeat ab 0o3} m]; list $c $m}
proc q5 {} {return [string repeat ab 0o3]}
proc r5 {} {set v [string repeat ab 0o3]; puts "<$v>"; string length $v}
puts [p5]
puts [catch {q5} m],$m
puts [catch {r5} m],$m

proc p6 {} {set c [catch {string repeat ab 1_0} m]; list $c $m}
proc q6 {} {return [string repeat ab 1_0]}
proc r6 {} {set v [string repeat ab 1_0]; puts "<$v>"; string length $v}
puts [p6]
puts [catch {q6} m],$m
puts [catch {r6} m],$m

