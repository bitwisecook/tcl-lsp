proc p0 {} {set c [catch {split {} ,} m]; list $c $m}
proc q0 {} {return [split {} ,]}
proc r0 {} {set v [split {} ,]; puts "<$v>"; string length $v}
puts [p0]
puts [catch {q0} m],$m
puts [catch {r0} m],$m

proc p1 {} {set c [catch {split {} {}} m]; list $c $m}
proc q1 {} {return [split {} {}]}
proc r1 {} {set v [split {} {}]; puts "<$v>"; string length $v}
puts [p1]
puts [catch {q1} m],$m
puts [catch {r1} m],$m

proc p2 {} {set c [catch {split abc {}} m]; list $c $m}
proc q2 {} {return [split abc {}]}
proc r2 {} {set v [split abc {}]; puts "<$v>"; string length $v}
puts [p2]
puts [catch {q2} m],$m
puts [catch {r2} m],$m

proc p3 {} {set c [catch {split a,b ,} m]; list $c $m}
proc q3 {} {return [split a,b ,]}
proc r3 {} {set v [split a,b ,]; puts "<$v>"; string length $v}
puts [p3]
puts [catch {q3} m],$m
puts [catch {r3} m],$m

proc p4 {} {set c [catch {split {a b}} m]; list $c $m}
proc q4 {} {return [split {a b}]}
proc r4 {} {set v [split {a b}]; puts "<$v>"; string length $v}
puts [p4]
puts [catch {q4} m],$m
puts [catch {r4} m],$m

proc p5 {} {set c [catch {split a,,b ,} m]; list $c $m}
proc q5 {} {return [split a,,b ,]}
proc r5 {} {set v [split a,,b ,]; puts "<$v>"; string length $v}
puts [p5]
puts [catch {q5} m],$m
puts [catch {r5} m],$m

proc p6 {} {set c [catch {split {a{b} {}} m]; list $c $m}
proc q6 {} {return [split {a{b} {}]}
proc r6 {} {set v [split {a{b} {}]; puts "<$v>"; string length $v}
puts [p6]
puts [catch {q6} m],$m
puts [catch {r6} m],$m

proc p7 {} {set c [catch {split "a\nb" "\n"} m]; list $c $m}
proc q7 {} {return [split "a\nb" "\n"]}
proc r7 {} {set v [split "a\nb" "\n"]; puts "<$v>"; string length $v}
puts [p7]
puts [catch {q7} m],$m
puts [catch {r7} m],$m

