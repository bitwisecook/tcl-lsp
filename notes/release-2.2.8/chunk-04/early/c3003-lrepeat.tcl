proc p0 {} {set c [catch {lrepeat 0 a} m]; list $c $m}
proc q0 {} {return [lrepeat 0 a]}
proc r0 {} {set v [lrepeat 0 a]; puts "<$v>"; string length $v}
puts [p0]
puts [catch {q0} m],$m
puts [catch {r0} m],$m

proc p1 {} {set c [catch {lrepeat 0} m]; list $c $m}
proc q1 {} {return [lrepeat 0]}
proc r1 {} {set v [lrepeat 0]; puts "<$v>"; string length $v}
puts [p1]
puts [catch {q1} m],$m
puts [catch {r1} m],$m

proc p2 {} {set c [catch {lrepeat 1} m]; list $c $m}
proc q2 {} {return [lrepeat 1]}
proc r2 {} {set v [lrepeat 1]; puts "<$v>"; string length $v}
puts [p2]
puts [catch {q2} m],$m
puts [catch {r2} m],$m

proc p3 {} {set c [catch {lrepeat 3 a} m]; list $c $m}
proc q3 {} {return [lrepeat 3 a]}
proc r3 {} {set v [lrepeat 3 a]; puts "<$v>"; string length $v}
puts [p3]
puts [catch {q3} m],$m
puts [catch {r3} m],$m

proc p4 {} {set c [catch {lrepeat 2 a b} m]; list $c $m}
proc q4 {} {return [lrepeat 2 a b]}
proc r4 {} {set v [lrepeat 2 a b]; puts "<$v>"; string length $v}
puts [p4]
puts [catch {q4} m],$m
puts [catch {r4} m],$m

proc p5 {} {set c [catch {lrepeat -1 a} m]; list $c $m}
proc q5 {} {return [lrepeat -1 a]}
proc r5 {} {set v [lrepeat -1 a]; puts "<$v>"; string length $v}
puts [p5]
puts [catch {q5} m],$m
puts [catch {r5} m],$m

proc p6 {} {set c [catch {lrepeat 0x2 a} m]; list $c $m}
proc q6 {} {return [lrepeat 0x2 a]}
proc r6 {} {set v [lrepeat 0x2 a]; puts "<$v>"; string length $v}
puts [p6]
puts [catch {q6} m],$m
puts [catch {r6} m],$m

proc p7 {} {set c [catch {lrepeat 010 a} m]; list $c $m}
proc q7 {} {return [lrepeat 010 a]}
proc r7 {} {set v [lrepeat 010 a]; puts "<$v>"; string length $v}
puts [p7]
puts [catch {q7} m],$m
puts [catch {r7} m],$m

proc p8 {} {set c [catch {lrepeat 2.0 a} m]; list $c $m}
proc q8 {} {return [lrepeat 2.0 a]}
proc r8 {} {set v [lrepeat 2.0 a]; puts "<$v>"; string length $v}
puts [p8]
puts [catch {q8} m],$m
puts [catch {r8} m],$m

proc p9 {} {set c [catch {lrepeat " 2 " a} m]; list $c $m}
proc q9 {} {return [lrepeat " 2 " a]}
proc r9 {} {set v [lrepeat " 2 " a]; puts "<$v>"; string length $v}
puts [p9]
puts [catch {q9} m],$m
puts [catch {r9} m],$m

proc p10 {} {set c [catch {lrepeat x a} m]; list $c $m}
proc q10 {} {return [lrepeat x a]}
proc r10 {} {set v [lrepeat x a]; puts "<$v>"; string length $v}
puts [p10]
puts [catch {q10} m],$m
puts [catch {r10} m],$m

proc p11 {} {set c [catch {lrepeat 0o3 a} m]; list $c $m}
proc q11 {} {return [lrepeat 0o3 a]}
proc r11 {} {set v [lrepeat 0o3 a]; puts "<$v>"; string length $v}
puts [p11]
puts [catch {q11} m],$m
puts [catch {r11} m],$m

proc p12 {} {set c [catch {lrepeat 1_0 a} m]; list $c $m}
proc q12 {} {return [lrepeat 1_0 a]}
proc r12 {} {set v [lrepeat 1_0 a]; puts "<$v>"; string length $v}
puts [p12]
puts [catch {q12} m],$m
puts [catch {r12} m],$m

proc p13 {} {set c [catch {lrepeat 0b11 a} m]; list $c $m}
proc q13 {} {return [lrepeat 0b11 a]}
proc r13 {} {set v [lrepeat 0b11 a]; puts "<$v>"; string length $v}
puts [p13]
puts [catch {q13} m],$m
puts [catch {r13} m],$m

