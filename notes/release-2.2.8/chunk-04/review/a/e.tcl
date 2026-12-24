### sub_neg
proc p {} {set r {}; foreach a {5 -3} {lappend r [expr {-(-$a)}] [expr {0 - $a}] [expr {$a - (3 - $a)}] [expr {$a ? ($a ? 1 : 2) : 3}] [expr {-($a ? 1 : 2) + 0}]}; return $r}
puts [p]
### tern_func
proc p {a} {return [expr {abs(($a ? 0 : 1) ? 2 : -3) + 0}]}
puts [p 1][p 0]
### tern_unary
proc p {a} {return [expr {!($a ? 0 : 1) ? 2+0 : 3+0}]}
puts [p 1][p 0]
### tern_bin
proc p {a} {return [expr {($a ? 0 : 1) + 1 ? 2+0 : ($a?4:5)+1+1}]}
puts [p 1][p 0]
### zero_mul
proc p {} {foreach a {1.5 abc 2 Inf} {puts [catch {expr {$a * 0}} m]:$m; puts [catch {expr {$a - $a}} m]:$m; puts [catch {expr {$a + 0}} m]:$m; puts [catch {expr {$a && 0}} m]:$m; puts [catch {expr {$a || 1}} m]:$m; puts [catch {expr {$a == $a}} m]:$m}}
p
### zero_mul2
proc p {a} {puts [catch {expr {$a * 0}} m]:$m; puts [catch {expr {$a + 0}} m]:$m; puts [catch {expr {$a == 3 && 0}} m]:$m;puts [catch {expr {0 && $a}} m]:$m; if {$a > 3 || 1} {puts y}; if {$a eq "x" && 0} {puts n}; if {!$a && 0} {puts n}}
catch {p 1.5} m; puts $m; catch {p abc} m; puts $m; catch {p 0x10} m; puts $m
### bool_word
proc p {a} {if {$a && 1} {puts y}; if {$a || 0} {puts y}; puts [expr {$a && 1}]; puts [expr {$a || 0}]; puts [expr {!!$a}]; puts [expr {$a && true}]}
p yes; p 7; p 0.5
### and_and
proc p {a b} {set r [expr {$a && ($b && 0)}]; puts $r; set r [expr {$a || $b || 1}]; puts $r; set r [expr {($a && $b) || 1}]; puts $r; set r [expr {$a && 0 && $b}]; puts $r;  set r [expr {0 && $b || $a}]; puts $r}
puts [catch {p 0 abc} m]:$m; puts [catch {p 1 abc} m]:$m; puts [catch {p abc 1} m]:$m; p 1 1
### and_float
proc p {} {foreach a {1 0} {puts [expr {0.0 || $a}]; puts [expr {0.5 || $a}]; puts [expr {$a && 0.0}]; puts [expr {$a || 2}]; puts [expr {$a || -1}]}}
p
### and_big
proc p {} {foreach a {1 0} {puts [expr {99999999999999999999 || $a}]; puts [expr {$a || 99999999999999999999}]}}
p
### undefined
puts [catch {expr {$zz && 0}} m]:$m
puts [catch {if {$zz || 1} {puts y}} m]:$m
### undefined2
proc p {} {if {[info exists x]} {}; set y 5; if {$y} {unset -nocomplain y}; return [expr {$y || 1}]}
puts [catch p m]:$m
### undefined3
proc p {} {foreach x {} {}; return [expr {$x && 0}]}
puts [catch p m]:$m
### undefined4
proc p {} {foreach x {} {set y 1}; return [expr {$y == 1 && 0}]}
puts [catch p m]:$m
### undefined5
proc p {n} {for {set i 0} {$i < $n} {incr i} {set y 1}; if {$y == 1 || 1} {return a}; return b}
puts [catch {p 0} m]:$m
### undefined6
proc p {n} {catch {set y [llength $n]}; if {$y || 1} {return a}; return b}
puts [catch {p "\{"} m]:$m
### undefined7
proc p {n} {catch {set y [llength $n]}; return [expr {$y * 0}]}
puts [catch {p "\{"} m]:$m
### undefined8
proc p {} {set a 5; unset a; return [expr {$a * 0}]}
puts [catch p m]:$m
### undefined9
proc p {} {set a 5; unset a; if {$a == $a} {return x}; return [expr {$a - $a}]}
puts [catch p m]:$m
### undefinedA
proc p {} {set a 5; unset a; if {$a} {return x}; puts $a; return y}
puts [catch p m]:$m
### undefinedB
proc p {} {set a 5; unset a; if $a {return x}; return y}
puts [catch p m]:$m
### nan
proc p {} {foreach a {NaN} {puts [catch {expr {$a && 0}} m]:$m; puts [catch {expr {NaN && 0}} m]:$m; puts [catch {expr {NaN || 1}} m]:$m; puts [catch {expr {NaN == 1 && 0}} m]:$m}}
if {$tcl_version > 8.4} p
### lit_word
puts [catch {expr {"abc" && 0}} m]:$m; puts [catch {expr {"" || 1}} m]:$m; puts [catch {expr {"yes" && 0}} m]:$m; puts [catch {expr {{a b} == 1 && 0}} m]:$m; puts [catch {expr {"[set zz]" == 1 && 0}} m]:$m; puts [catch {expr {"$zz" == 1 && 0}} m]:$m
### oct
puts [catch {expr {08 && 0}} m]; puts [catch {if {09 == 1 && 0} {}} m]; puts [catch {if {"08" && 0} {}} m]
### mathf
proc p {a} {return [expr {round($a) && 0}]}
puts [catch {p abc} m]; puts [p 2.4]
### o117_misc
proc p {a} {if {[string length $a]} {puts 1}; if {![string length $a]} {puts 2}; if {0 == [string length $a]} {puts 3}; if {[string length $a] != 0} {puts 4}; if {[string length $a] > 0} {puts 5}; puts [expr {[string length $a] == 0}]; if {[string length [string trim $a]] == 0} {puts 6}; if {[string length "a${a}"] == 0} {puts 7}; if {[string length "\$a"] == 0} {puts 7}; if {[string length {}] == 0} {puts 8}}
p {}; p { }; p abc; p 0
### o117_pre
proc p {a} {if {[string length $a] == 0 && $a eq ""} {puts 1}; if {([string length $a;]) == 0} {puts 1}; if {[::string length $a] == 0} {puts 2}; if {[string leng $a] == 0} {puts 3}; if {[ string length $a ] == 0} {puts 4}; if {[string   length  $a] == 0} {puts 4}; if {[{string} "length" $a] == 0} {puts 5}}
p {}; p x
### o117_br
proc p {a} {if {[string length {a
b}] == 0} {puts 1}; if {[string length {\}}] == 0} {puts 1}; if {[string length "\}"] == 0} {puts 1}; if {[string length "a\"b"] == 0} {puts 1}; if {[string length {$a"}] == 0} {puts 1}; if {[string length "[list "x" $a]"] == 0} {puts 1}; if {[string length ${a}] == 0} {puts 1}}
p x; p {}
### o117_brnl
proc p {a} {if {[string length "a \
b"] == 0} {puts 1}; if {[string length $a
] == 0} {puts z}}
p x; p {}
### tail_var
proc p {a} {set q {[x] \} "}; return [expr {$q eq $a ? {[x]} : "\$q"}]}
puts [p 1]; puts [p {[x] \} "}]
