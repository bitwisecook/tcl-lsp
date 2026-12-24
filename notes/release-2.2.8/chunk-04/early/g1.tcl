### tern-cond
proc f {a b c d e} { expr {($a ? $b : $c) ? $d : $e} }
puts [f 1 0 1 d e]; puts [f 0 1 0 d e]; puts [f 0 0 1 d e]
### tern-cond-red
proc f {a b c d e} { expr {($a ? $b : $c) ? $d + 0 : $e} }
puts [f 1 0 1 5 6]; puts [f 0 1 0 5 6]
### tern-cond-if
proc f {a b c} { set k 1; if {($a ? $b : $c) ? $k : 0} {return y}; return n }
puts [f 1 0 1]; puts [f 0 1 0]; puts [f 0 0 1]
### tern-in-binop
proc f {a b} { set k 1; if {($a ? 1 : 0) + $k == 2 && !($b ? 0 : 1)} {return y}; return n }
puts [f 1 0]; puts [f 0 1]; puts [f 1 1]
### pow-assoc
proc f {a b} { set k 2; if {($a ** $b) ** $k == 64} {return y}; return n }
if {[info tclversion] > 8.4} {puts [f 2 3]; puts [f 2 1]}
### neg-pow
proc f {a} { set k 2; if {(-$a) ** $k == 4} {return y}; return n }
if {[info tclversion] > 8.4} {puts [f 2]}
### sub-assoc
proc f {a b c} { set k 2; if {$a - ($b - $c) == $k} {return y}; return n }
puts [f 1 2 3]; puts [f 5 2 1]
### unary-unary
proc f {a} { set k 2; if {- -$a == $k && !!$a} {return y}; return n }
puts [f 2]; puts [f 1]
### o115-nested
proc f {a} { expr {[expr {$a}] eq "1"} }
puts [f 01]; puts [f 1]; puts [f 1.0]
### o115-nested2
proc f {a b} { expr {[expr {$a + $b}] * 2} }
puts [f 1 2]
### o115-str
proc f {a} { expr {[expr {$a ? "yes" : "no"}] eq "yes"} }
puts [f 1]; puts [f 0]
### o115-num
proc f {a} { expr {[expr {$a}] + 1} }
puts [catch {f abc} m]; puts $m; puts [f 0x10]
### o115-space
proc f {a} { expr {[expr $a] + 1} }
puts [f "1 + 2"]
### o115-quoted
proc f {a} { expr {2 * [expr "$a"]} }
puts [f "1 + 2"]
### o115-lit
puts [expr {[expr {1e3}] eq "1000.0"}]
puts [expr {[expr {0x10}] eq "16"}]
puts [string length [expr {[expr {0x10}]}]]
### o115-err
proc f {a} { expr {[expr {$a}]} }
puts [catch {f abc} m]; puts $m; puts [f 0x10]; puts [f " 5 "]; puts [f true]
### o101-space
set x [expr {"a b"}]
puts $x
puts [expr {"hello world"}]
### o101-space2
proc f {} { return [expr {"a b" eq "a b" ? "x y" : "z"}] }
puts [f]
### o101-meta
puts [expr {"a;b"}]; puts [expr {{$x}}]; puts [expr {"\[foo\]"}]; puts [expr {""}]; puts [expr {"a\nb"}]
### o101-inq
puts "v=[expr {"a b"}]"
puts "v=[expr {{$q}}]"
### o100-list
proc f {} { set l {a b}; puts $l; foreach x $l {puts $x}; puts "<$l>"; puts [llength $l] }
f
### o100-brace
proc f {} { set l "\{"; puts $l; puts "<$l>"; puts [string length $l] }
f
### o100-if
proc f {} { set l {a b}; if {$l eq "a b"} {puts y} else {puts n}; if {[llength $l] == 2} {puts 2} }
f
### o100-dollar
proc f {} { set l {$x [y]}; puts $l; puts "<$l>"; if {$l eq {$x [y]}} {puts y} }
f
### o100-switch
proc f {} { set l {a b}; switch $l {"a b" {puts y} default {puts n}}; switch -- $l "a b" {puts y} default {puts n} }
f
### o112-last
proc f {} { set x 5; if {0} {set y 1} }
puts <[f]>
proc g {} { set x 5; if {1} {set y 1} }
puts <[g]>
proc h {} { set x 5; while {0} {set y 1} }
puts <[h]>
### o112-last2
proc f {a} { if {$a} {incr a; if {0} {puts z}} }
puts <[f 1]>
proc g {a} { incr a; switch a {b {set q 1}} }
puts <[g 1]>
proc h {a} { incr a; foreach x {} {puts $x} }
puts <[h 1]>
proc i {a} { incr a; for {set k 0} {0} {} {puts $x} }
puts <[i 1]>
### o104-trail
proc f {a} { set s ""; append s a; append s "b "; append s $a; return $s }
puts <[f 1]>
proc g {} { set s ""; append s a; append s "b "; return $s }
puts <[g]>
proc h {} { set s ""; append s "a "; append s " b"; append s " "; puts <$s> }
h
### o104-str
set s "x "
append s "y "
append s {z }
puts <$s>
### o110
proc f {a b} { if {!($a == $b)} {return n}; return y }
puts [f 1 1.0]; puts [f a b]
proc g {a} { if {$a && $a} {return y}; return n }
puts [g 1]
proc h {a} { expr {$a || 1} }
puts [catch {h x} m]; puts $m
proc i {a} { expr {$a && 1} }
puts [i 5]
proc j {a} { expr {!!$a} }
puts [j 5]
### o122
proc loop {n acc} { if {$n == 0} {return $acc}; set z $acc; return [loop [expr {$n-1}] [expr {$acc+$n}]] }
puts [loop 5 0]
### o122-local
proc loop {n} { if {$n == 0} {return [info exists z]}; set z $n; return [loop [expr {$n-1}]] }
puts [loop 5]
### o122-level
proc loop {n} { if {$n == 0} {return [info level]}; return [loop [expr {$n-1}]] }
puts [loop 5]
### o122-level0
proc loop {n} { if {$n == 0} {return [info level 0]}; return [loop [expr {$n-1}]] }
puts [loop 5]
### o122-uplevel
proc loop {n} { if {$n == 0} {return [uplevel 1 {info level 0}]}; return [loop [expr {$n-1}]] }
puts [loop 3]
