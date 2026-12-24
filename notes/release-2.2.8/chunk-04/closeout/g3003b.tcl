### split-empty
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

### lrepeat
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

### string-repeat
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

### collect
proc p0 {} {set c [catch {llength {a {b c}}} m]; list $c $m}
proc q0 {} {return [llength {a {b c}}]}
proc r0 {} {set v [llength {a {b c}}]; puts "<$v>"; string length $v}
puts [p0]
puts [catch {q0} m],$m
puts [catch {r0} m],$m

proc p1 {} {set c [catch {lindex {a b c} end-1} m]; list $c $m}
proc q1 {} {return [lindex {a b c} end-1]}
proc r1 {} {set v [lindex {a b c} end-1]; puts "<$v>"; string length $v}
puts [p1]
puts [catch {q1} m],$m
puts [catch {r1} m],$m

proc p2 {} {set c [catch {lindex {a b c} 1+1} m]; list $c $m}
proc q2 {} {return [lindex {a b c} 1+1]}
proc r2 {} {set v [lindex {a b c} 1+1]; puts "<$v>"; string length $v}
puts [p2]
puts [catch {q2} m],$m
puts [catch {r2} m],$m

proc p3 {} {set c [catch {lindex {a b} 5} m]; list $c $m}
proc q3 {} {return [lindex {a b} 5]}
proc r3 {} {set v [lindex {a b} 5]; puts "<$v>"; string length $v}
puts [p3]
puts [catch {q3} m],$m
puts [catch {r3} m],$m

proc p4 {} {set c [catch {lrange {a b c d} 1 end} m]; list $c $m}
proc q4 {} {return [lrange {a b c d} 1 end]}
proc r4 {} {set v [lrange {a b c d} 1 end]; puts "<$v>"; string length $v}
puts [p4]
puts [catch {q4} m],$m
puts [catch {r4} m],$m

proc p5 {} {set c [catch {lrange {a b c} -1 1} m]; list $c $m}
proc q5 {} {return [lrange {a b c} -1 1]}
proc r5 {} {set v [lrange {a b c} -1 1]; puts "<$v>"; string length $v}
puts [p5]
puts [catch {q5} m],$m
puts [catch {r5} m],$m

proc p6 {} {set c [catch {join {a b c} -} m]; list $c $m}
proc q6 {} {return [join {a b c} -]}
proc r6 {} {set v [join {a b c} -]; puts "<$v>"; string length $v}
puts [p6]
puts [catch {q6} m],$m
puts [catch {r6} m],$m

proc p7 {} {set c [catch {lreverse {a b c}} m]; list $c $m}
proc q7 {} {return [lreverse {a b c}]}
proc r7 {} {set v [lreverse {a b c}]; puts "<$v>"; string length $v}
puts [p7]
puts [catch {q7} m],$m
puts [catch {r7} m],$m

proc p8 {} {set c [catch {concat a {b c} { d }} m]; list $c $m}
proc q8 {} {return [concat a {b c} { d }]}
proc r8 {} {set v [concat a {b c} { d }]; puts "<$v>"; string length $v}
puts [p8]
puts [catch {q8} m],$m
puts [catch {r8} m],$m

proc p9 {} {set c [catch {lsearch {a b c} b} m]; list $c $m}
proc q9 {} {return [lsearch {a b c} b]}
proc r9 {} {set v [lsearch {a b c} b]; puts "<$v>"; string length $v}
puts [p9]
puts [catch {q9} m],$m
puts [catch {r9} m],$m

proc p10 {} {set c [catch {lsort {c a b}} m]; list $c $m}
proc q10 {} {return [lsort {c a b}]}
proc r10 {} {set v [lsort {c a b}]; puts "<$v>"; string length $v}
puts [p10]
puts [catch {q10} m],$m
puts [catch {r10} m],$m

proc p11 {} {set c [catch {lindex {a {b c}} 1 0} m]; list $c $m}
proc q11 {} {return [lindex {a {b c}} 1 0]}
proc r11 {} {set v [lindex {a {b c}} 1 0]; puts "<$v>"; string length $v}
puts [p11]
puts [catch {q11} m],$m
puts [catch {r11} m],$m

proc p12 {} {set c [catch {lrange {a  b   c} 0 1} m]; list $c $m}
proc q12 {} {return [lrange {a  b   c} 0 1]}
proc r12 {} {set v [lrange {a  b   c} 0 1]; puts "<$v>"; string length $v}
puts [p12]
puts [catch {q12} m],$m
puts [catch {r12} m],$m

proc p13 {} {set c [catch {lindex {a b c} 010} m]; list $c $m}
proc q13 {} {return [lindex {a b c} 010]}
proc r13 {} {set v [lindex {a b c} 010]; puts "<$v>"; string length $v}
puts [p13]
puts [catch {q13} m],$m
puts [catch {r13} m],$m

proc p14 {} {set c [catch {list a {b c} {}} m]; list $c $m}
proc q14 {} {return [list a {b c} {}]}
proc r14 {} {set v [list a {b c} {}]; puts "<$v>"; string length $v}
puts [p14]
puts [catch {q14} m],$m
puts [catch {r14} m],$m

proc p15 {} {set c [catch {linsert {a b} 1 x} m]; list $c $m}
proc q15 {} {return [linsert {a b} 1 x]}
proc r15 {} {set v [linsert {a b} 1 x]; puts "<$v>"; string length $v}
puts [p15]
puts [catch {q15} m],$m
puts [catch {r15} m],$m

proc p16 {} {set c [catch {lreplace {a b c} 0 0} m]; list $c $m}
proc q16 {} {return [lreplace {a b c} 0 0]}
proc r16 {} {set v [lreplace {a b c} 0 0]; puts "<$v>"; string length $v}
puts [p16]
puts [catch {q16} m],$m
puts [catch {r16} m],$m

proc p17 {} {set c [catch {string range abc 1 end} m]; list $c $m}
proc q17 {} {return [string range abc 1 end]}
proc r17 {} {set v [string range abc 1 end]; puts "<$v>"; string length $v}
puts [p17]
puts [catch {q17} m],$m
puts [catch {r17} m],$m

proc p18 {} {set c [catch {string index abc 1} m]; list $c $m}
proc q18 {} {return [string index abc 1]}
proc r18 {} {set v [string index abc 1]; puts "<$v>"; string length $v}
puts [p18]
puts [catch {q18} m],$m
puts [catch {r18} m],$m

proc p19 {} {set c [catch {string map {a b} aab} m]; list $c $m}
proc q19 {} {return [string map {a b} aab]}
proc r19 {} {set v [string map {a b} aab]; puts "<$v>"; string length $v}
puts [p19]
puts [catch {q19} m],$m
puts [catch {r19} m],$m

proc p20 {} {set c [catch {string length "\u00e9"} m]; list $c $m}
proc q20 {} {return [string length "\u00e9"]}
proc r20 {} {set v [string length "\u00e9"]; puts "<$v>"; string length $v}
puts [p20]
puts [catch {q20} m],$m
puts [catch {r20} m],$m

proc p21 {} {set c [catch {dict get {a 1 b 2} b} m]; list $c $m}
proc q21 {} {return [dict get {a 1 b 2} b]}
proc r21 {} {set v [dict get {a 1 b 2} b]; puts "<$v>"; string length $v}
puts [p21]
puts [catch {q21} m],$m
puts [catch {r21} m],$m

proc p22 {} {set c [catch {join {a {b c}}} m]; list $c $m}
proc q22 {} {return [join {a {b c}}]}
proc r22 {} {set v [join {a {b c}}]; puts "<$v>"; string length $v}
puts [p22]
puts [catch {q22} m],$m
puts [catch {r22} m],$m

proc p23 {} {set c [catch {lassign {1 2 3} q} m]; list $c $m}
proc q23 {} {return [lassign {1 2 3} q]}
proc r23 {} {set v [lassign {1 2 3} q]; puts "<$v>"; string length $v}
puts [p23]
puts [catch {q23} m],$m
puts [catch {r23} m],$m

