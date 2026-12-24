### fe-arith
proc p {} { set n 1; foreach y {1+1} {puts $y}; foreach y {$n+0} {puts $y}; foreach y "1 + 1" {puts $y} }
p
### fe-arith2
proc p {a} { foreach y {$a + 0 } {puts $y}; foreach y {!($a == 1)} {puts $y} }
p 3
### fe-unq
proc p {} { set l {a b}; foreach y $l {puts $y}; foreach y "x $l" {puts $y}; foreach y [list $l c] {puts $y} }
p
### fe-two
proc p {} { set l {a b}; set m {c d}; foreach x $l y $m {puts $x$y} }
p
### fe-expr
proc p {a} { foreach y [expr {1 + 2}] {puts $y}; foreach y {[expr {1}]} {puts $y} }
p 1
### fe-dq
proc p {} { set l {a "b c" d}; foreach y $l {puts $y} }
p
### fe-one
proc p {} { set l {a;b}; foreach y $l {puts $y}; set e {}; foreach y $e {puts $y} }
p
### qs-dollar
proc p {} { set l abc; set abc 5; puts "$$l"; puts "$:$l"; set m :a; puts "$:$m"; set n "(x)"; puts "$$n" }
p
### qs-dollar2
proc p {} { set l abc; puts "cost $$l"; puts x$$l }
p
### qs-hex
proc p {} { set l 1; puts "\x4$l"; puts "\u4$l"; puts "\6$l"; puts "\x$l" }
p
### qs-bareq
proc p {} { set l 1; puts x"$l; puts x"$l"y; puts a$l; puts {*}$l }
p
### qs-bareq2
proc p {} { set l {a b}; puts x"$l; puts x\"$l; puts x\ $l; puts a$l }
p
### qs-brace
proc p {} { set l "\{"; set m "\}"; puts "x$l"; puts "x$m$l"; puts "$l$m"; puts <$l>; puts "a\{$m" }
p
### qs-semi
proc p {} { set l "a;b"; puts "x$l"; puts x$l; set n "a\nb"; puts "x$n"; puts x$n; set t "a\tb"; puts "x$t" }
p
### qs-in-if
proc p {a} { set l "\}"; if {$a} {puts "x$l"}; foreach i {1 2} {puts "$l$i"} }
p 1
### qs-129
proc p {} { puts "x[string range "a\{b" 0 1]"; puts "[string toupper {a b}]\}"; puts "y[lindex {\} b} 0]" }
p
### qs-hash
proc p {} { set l "#a"; puts "$l"; puts $l; puts $l$l }
p
### qs-arr
proc p {} { set l a; set x(a) 5; puts "$x($l)"; puts "$l\(b)"; puts "${l}(b)" }
p
### ex-lit
proc p {a} { set l {$q}; set m {[x]}; set n "\{"; set o "a\"b"; set b "a\\b"
 if {$a eq $l} {puts l}; if {$a eq $m} {puts m}; if {$a eq $n} {puts n}; if {$a eq $o} {puts o}; if {$a eq $b} {puts b}; puts -}
p {$q}; p {[x]}; p "\{"; p "a\"b"; p "a\\b"
### ex-lit2
proc p {a} { set n "\}"; set r [expr {$a eq $n}]; puts $r; while {$a eq $n} {puts w; break}; for {set i 0} {$a ne $n && $i < 1} {incr i} {puts f} }
p "\}"; p b
### ex-bare
proc p {a} { set l {$a}; if $l {puts y}; set m {1 + 0}; if $m {puts z}; if "$m" {puts q}; if $m==1 {puts r} }
p 1
### ex-bare2
proc p {a} { set l abc; if [string equal $a $l] {puts y}; if "[string length $a] > 2" {puts z}; if {"$a" eq "$l"} {puts q}; if {"x$l" eq "x$a"} {puts r} }
p abc
### ex-sub
proc p {a} { set l {a b}; if {[string equal $a $l]} {puts y}; if {[llength $l] == 2} {puts z} }
p {a b}
### sw
proc p {a} { set l {$a}; switch -- $a $l {puts one} b {puts two}; switch $l {{$a} {puts three} default {puts four}} }
p b
### while-bare
proc p {} { set n 3; while $n {incr n -1; puts $n; if {$n < 1} break} }
p
### app-ws
proc p {} { set x 0; set l h; append l "$x "; puts <$l>; set m h; append m " $x"; append m "$x\t"; puts <$m>; set q {}; lappend q "$x "; lappend q " $x"; puts <$q> }
p
