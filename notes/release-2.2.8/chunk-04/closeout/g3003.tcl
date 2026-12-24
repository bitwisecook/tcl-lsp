### split-empty-0
proc p {} {set c [catch {split {} ,} m]; list $c $m}
proc q {} {return [split {} ,]}
proc r {} {set v [split {} ,]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### split-empty-1
proc p {} {set c [catch {split {} {}} m]; list $c $m}
proc q {} {return [split {} {}]}
proc r {} {set v [split {} {}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### split-empty-2
proc p {} {set c [catch {split abc {}} m]; list $c $m}
proc q {} {return [split abc {}]}
proc r {} {set v [split abc {}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### split-empty-3
proc p {} {set c [catch {split a,b ,} m]; list $c $m}
proc q {} {return [split a,b ,]}
proc r {} {set v [split a,b ,]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### split-empty-4
proc p {} {set c [catch {split {a b}} m]; list $c $m}
proc q {} {return [split {a b}]}
proc r {} {set v [split {a b}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### split-empty-5
proc p {} {set c [catch {split a,,b ,} m]; list $c $m}
proc q {} {return [split a,,b ,]}
proc r {} {set v [split a,,b ,]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### split-empty-6
proc p {} {set c [catch {split {a{b} {}} m]; list $c $m}
proc q {} {return [split {a{b} {}]}
proc r {} {set v [split {a{b} {}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### split-empty-7
proc p {} {set c [catch {split "a\nb" "\n"} m]; list $c $m}
proc q {} {return [split "a\nb" "\n"]}
proc r {} {set v [split "a\nb" "\n"]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-0
proc p {} {set c [catch {lrepeat 0 a} m]; list $c $m}
proc q {} {return [lrepeat 0 a]}
proc r {} {set v [lrepeat 0 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-1
proc p {} {set c [catch {lrepeat 0} m]; list $c $m}
proc q {} {return [lrepeat 0]}
proc r {} {set v [lrepeat 0]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-2
proc p {} {set c [catch {lrepeat 1} m]; list $c $m}
proc q {} {return [lrepeat 1]}
proc r {} {set v [lrepeat 1]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-3
proc p {} {set c [catch {lrepeat 3 a} m]; list $c $m}
proc q {} {return [lrepeat 3 a]}
proc r {} {set v [lrepeat 3 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-4
proc p {} {set c [catch {lrepeat 2 a b} m]; list $c $m}
proc q {} {return [lrepeat 2 a b]}
proc r {} {set v [lrepeat 2 a b]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-5
proc p {} {set c [catch {lrepeat -1 a} m]; list $c $m}
proc q {} {return [lrepeat -1 a]}
proc r {} {set v [lrepeat -1 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-6
proc p {} {set c [catch {lrepeat 0x2 a} m]; list $c $m}
proc q {} {return [lrepeat 0x2 a]}
proc r {} {set v [lrepeat 0x2 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-7
proc p {} {set c [catch {lrepeat 010 a} m]; list $c $m}
proc q {} {return [lrepeat 010 a]}
proc r {} {set v [lrepeat 010 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-8
proc p {} {set c [catch {lrepeat 2.0 a} m]; list $c $m}
proc q {} {return [lrepeat 2.0 a]}
proc r {} {set v [lrepeat 2.0 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-9
proc p {} {set c [catch {lrepeat " 2 " a} m]; list $c $m}
proc q {} {return [lrepeat " 2 " a]}
proc r {} {set v [lrepeat " 2 " a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-10
proc p {} {set c [catch {lrepeat x a} m]; list $c $m}
proc q {} {return [lrepeat x a]}
proc r {} {set v [lrepeat x a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-11
proc p {} {set c [catch {lrepeat 0o3 a} m]; list $c $m}
proc q {} {return [lrepeat 0o3 a]}
proc r {} {set v [lrepeat 0o3 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-12
proc p {} {set c [catch {lrepeat 1_0 a} m]; list $c $m}
proc q {} {return [lrepeat 1_0 a]}
proc r {} {set v [lrepeat 1_0 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### lrepeat-13
proc p {} {set c [catch {lrepeat 0b11 a} m]; list $c $m}
proc q {} {return [lrepeat 0b11 a]}
proc r {} {set v [lrepeat 0b11 a]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### string-repeat-0
proc p {} {set c [catch {string repeat ab 0} m]; list $c $m}
proc q {} {return [string repeat ab 0]}
proc r {} {set v [string repeat ab 0]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### string-repeat-1
proc p {} {set c [catch {string repeat ab -1} m]; list $c $m}
proc q {} {return [string repeat ab -1]}
proc r {} {set v [string repeat ab -1]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### string-repeat-2
proc p {} {set c [catch {string repeat ab 0x2} m]; list $c $m}
proc q {} {return [string repeat ab 0x2]}
proc r {} {set v [string repeat ab 0x2]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### string-repeat-3
proc p {} {set c [catch {string repeat ab 010} m]; list $c $m}
proc q {} {return [string repeat ab 010]}
proc r {} {set v [string repeat ab 010]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### string-repeat-4
proc p {} {set c [catch {string repeat ab " 2 "} m]; list $c $m}
proc q {} {return [string repeat ab " 2 "]}
proc r {} {set v [string repeat ab " 2 "]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### string-repeat-5
proc p {} {set c [catch {string repeat ab 0o3} m]; list $c $m}
proc q {} {return [string repeat ab 0o3]}
proc r {} {set v [string repeat ab 0o3]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### string-repeat-6
proc p {} {set c [catch {string repeat ab 1_0} m]; list $c $m}
proc q {} {return [string repeat ab 1_0]}
proc r {} {set v [string repeat ab 1_0]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-0
proc p {} {set c [catch {llength {a {b c}}} m]; list $c $m}
proc q {} {return [llength {a {b c}}]}
proc r {} {set v [llength {a {b c}}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-1
proc p {} {set c [catch {lindex {a b c} end-1} m]; list $c $m}
proc q {} {return [lindex {a b c} end-1]}
proc r {} {set v [lindex {a b c} end-1]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-2
proc p {} {set c [catch {lindex {a b c} 1+1} m]; list $c $m}
proc q {} {return [lindex {a b c} 1+1]}
proc r {} {set v [lindex {a b c} 1+1]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-3
proc p {} {set c [catch {lindex {a b} 5} m]; list $c $m}
proc q {} {return [lindex {a b} 5]}
proc r {} {set v [lindex {a b} 5]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-4
proc p {} {set c [catch {lrange {a b c d} 1 end} m]; list $c $m}
proc q {} {return [lrange {a b c d} 1 end]}
proc r {} {set v [lrange {a b c d} 1 end]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-5
proc p {} {set c [catch {lrange {a b c} -1 1} m]; list $c $m}
proc q {} {return [lrange {a b c} -1 1]}
proc r {} {set v [lrange {a b c} -1 1]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-6
proc p {} {set c [catch {join {a b c} -} m]; list $c $m}
proc q {} {return [join {a b c} -]}
proc r {} {set v [join {a b c} -]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-7
proc p {} {set c [catch {lreverse {a b c}} m]; list $c $m}
proc q {} {return [lreverse {a b c}]}
proc r {} {set v [lreverse {a b c}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-8
proc p {} {set c [catch {concat a {b c} { d }} m]; list $c $m}
proc q {} {return [concat a {b c} { d }]}
proc r {} {set v [concat a {b c} { d }]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-9
proc p {} {set c [catch {lsearch {a b c} b} m]; list $c $m}
proc q {} {return [lsearch {a b c} b]}
proc r {} {set v [lsearch {a b c} b]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-10
proc p {} {set c [catch {lsort {c a b}} m]; list $c $m}
proc q {} {return [lsort {c a b}]}
proc r {} {set v [lsort {c a b}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-11
proc p {} {set c [catch {lindex {a {b c}} 1 0} m]; list $c $m}
proc q {} {return [lindex {a {b c}} 1 0]}
proc r {} {set v [lindex {a {b c}} 1 0]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-12
proc p {} {set c [catch {lrange {a  b   c} 0 1} m]; list $c $m}
proc q {} {return [lrange {a  b   c} 0 1]}
proc r {} {set v [lrange {a  b   c} 0 1]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-13
proc p {} {set c [catch {lindex {a b c} 010} m]; list $c $m}
proc q {} {return [lindex {a b c} 010]}
proc r {} {set v [lindex {a b c} 010]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-14
proc p {} {set c [catch {list a {b c} {}} m]; list $c $m}
proc q {} {return [list a {b c} {}]}
proc r {} {set v [list a {b c} {}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-15
proc p {} {set c [catch {linsert {a b} 1 x} m]; list $c $m}
proc q {} {return [linsert {a b} 1 x]}
proc r {} {set v [linsert {a b} 1 x]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-16
proc p {} {set c [catch {lreplace {a b c} 0 0} m]; list $c $m}
proc q {} {return [lreplace {a b c} 0 0]}
proc r {} {set v [lreplace {a b c} 0 0]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-17
proc p {} {set c [catch {string range abc 1 end} m]; list $c $m}
proc q {} {return [string range abc 1 end]}
proc r {} {set v [string range abc 1 end]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-18
proc p {} {set c [catch {string index abc 1} m]; list $c $m}
proc q {} {return [string index abc 1]}
proc r {} {set v [string index abc 1]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-19
proc p {} {set c [catch {string map {a b} aab} m]; list $c $m}
proc q {} {return [string map {a b} aab]}
proc r {} {set v [string map {a b} aab]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-20
proc p {} {set c [catch {string length "\u00e9"} m]; list $c $m}
proc q {} {return [string length "\u00e9"]}
proc r {} {set v [string length "\u00e9"]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-21
proc p {} {set c [catch {dict get {a 1 b 2} b} m]; list $c $m}
proc q {} {return [dict get {a 1 b 2} b]}
proc r {} {set v [dict get {a 1 b 2} b]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-22
proc p {} {set c [catch {join {a {b c}}} m]; list $c $m}
proc q {} {return [join {a {b c}}]}
proc r {} {set v [join {a {b c}}]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
### collect-23
proc p {} {set c [catch {lassign {1 2 3} q} m]; list $c $m}
proc q {} {return [lassign {1 2 3} q]}
proc r {} {set v [lassign {1 2 3} q]; puts "<$v>"; string length $v}
puts [p]
puts [catch {q} m],$m
puts [catch {r} m],$m
