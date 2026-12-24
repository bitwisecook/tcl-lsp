### g1
proc f {} {set {a\
b} 1; append {a\
b} 2; puts [set {a b}]}
f
### g2
set {a\
b} 1
append {a\
b} 2
puts ${a b}
### g3
proc f {} {set {a\b} 1; append {a\b} 2; puts ${a\b}}
f
### g4
proc f {} {set {a\\b} 1; append {a\\b} 2; puts ${a\\b}}
f
### g5
proc f {} {set {a\$b} 1; append {a\$b} 2; puts ${a\$b}}
f
### g6
proc f {} {set "a{b" 1; append "a{b" 2; puts [set "a{b"]; puts "}}}"}
f
### g7
set "a{b" 1
append "a{b" 2
puts [set "a{b"]
### g8
set a{b 1
append a{b 2
puts [set a{b]
### g9
proc f {} {set a"b 1; append a"b 2; puts [set a"b]}
f
### g10
proc f {} {set {a[b]} 1; append {a[b]} 2; puts [set {a[b]}]}
f
### g11
proc f {} {set {a{b}c} 1; append {a{b}c} 2; puts ${a{b}c}}
puts [catch f m]:$m
### g12
proc f {} {set {a{b}c} 1; append {a{b}c} 2; puts [set {a{b}c}]}
puts [catch f m]:$m
### g13
proc f {} {set {arr(a b)} 1; append {arr(a b)} 2; puts $arr(a b)}
f
### g14
proc f {} {set {arr(a b)} 1; append {arr(a b)} 2; puts [set {arr(a b)}]}
f
### g15
proc f {} {set "arr(a b)" 1; append "arr(a b)" 2; puts $arr(a b)}
f
### g16
set {arr(a $b)} 1
append {arr(a $b)} 2
puts [set {arr(a $b)}]
### g17
proc f {} {set {#x y} 1; append {#x y} 2; puts ${#x y}}
f
### g18
proc f {} {set {} 1; append {} 2; puts [set {}]}
f
### g19
proc f {} {set {a
b} 1; append {a
b} 2; puts ${a
b}}
f
### g20
if 1 "set {a;b} 1; append {a;b} 2; puts \${a;b}"
### g21
if 1 "set {a b} 1; append {a b} 2; puts \${a b}"
### g22
proc f {} {set {*}a 1; append {*}a 2; puts $a}
f
### g23
proc f {} {set {{*}a} 1; append {{*}a} 2; puts [set {{*}a}]}
f
### g24
proc f {} {set {a)b(} 1; append {a)b(} 2; puts ${a)b(}}
f
### g25
proc f {} {set {(x y)} 1; append {(x y)} 2; puts ${(x y)}}
f
### g26
proc f {} {set {a"b} 1; append {a"b} 2; puts ${a"b}}
f
### g27
proc f {} {set {"ab} 1; append {"ab} 2; puts ${"ab}}
f
### g28
proc f {} {set my\ var 1; puts ${my var}}
f
### g29
proc f {} {set a\$b 1; puts ${a$b}}
f
### g30
proc f {} {set a\$b 1; append a\$b 2; puts ${a$b}}
f
### g31
proc f {} {set "a\tb" 1; append "a\tb" 2; puts ${a	b}}
f
### g32
proc f {} {set {a	b} 1; append {a	b} 2; puts ${a	b}}
f
### g33
proc f {} {set "a\tb" 1; puts ${a	b}}
f
### g34
proc f {} {lappend "a{b" 1; lappend "a{b" 2; puts [set "a{b"]; puts "}}}"}
f
### g35
proc f {} {set my\ var 1; set {my var} 2; puts ${my var}}
f
### g36
proc f {} {set \x61 1; append a 2; puts $a}
f
### g37
proc f {} {set \x61 1; puts $a}
f
### h1
cd [file dirname [info script]]
proc f {} {set l old; catch {foreachLine l nofile {}}; puts $l}
f
### h2
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set {l m} 1; foreachLine {l m} t.txt {puts ${l m}}; puts <${l m}>}
f
### h3
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set {l m} 1; foreachLine {l m} t.txt {set z ${l m}}; if {${l m} == 1} {puts one} else {puts z}}
f
### h4
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
set l old; catch {foreachLine l nofile {}}; puts $l
### h5
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set l 1; foreachLine {l m} t.txt {}; puts $l}
f
### h6
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {catch {foreachLine {} t.txt {puts ok}} m; puts $m}
f
### h7
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set b 5; foreachLine l t.txt {if {$l eq "b"} {unset b}}; puts [info exists b]}
f
### h8
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {try {foreachLine l t.txt {if {$l eq "b"} {error boo$l}}} on error m {puts $m}; puts $l}
f
### h9
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc p {f} {foreachLine l $f {return $l}}
proc f {} {puts [p t.txt]; puts [p t.txt]}
f
### h10
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set l 7; foreachLine l t.txt {set l 8; puts $l}; puts [string length $l]}
f
### h11
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc c {n} {if {$n == 0} {return 0}; foreachLine l t.txt {return [c [expr {$n-1}]]}}
puts [c 5]
