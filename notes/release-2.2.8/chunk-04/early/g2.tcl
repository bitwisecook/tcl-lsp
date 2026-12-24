### tern-ic
proc f {a b c} { set x 3; set r [expr {($a ? $b : $c) ? $x + 0 : 9}]; return $r }
puts [f 1 0 1]; puts [f 0 1 0]; puts [f 1 1 0]
### tern-not
proc f {a b c} { set r [expr {!($a == $b) ? !($a ? $b : $c) ? 5 : 6 : 7}]; return $r }
puts [f 1 0 1]; puts [f 0 1 0]; puts [f 1 1 0]
### tern-ret
proc f {a b c n} { incr n; return [expr {($a ? $b : $c) ? $n - 0 : $n * 1}] }
puts [f 1 0 1 3]; puts [f 0 1 0 3]; puts [f 0 0 1 3]
### tern-chain
proc f {a b n} { incr n; return [expr {($a ? 0 : 1) ? $n * 1 : ($b ? 7 : 8)}] }
puts [f 1 0 3]; puts [f 0 1 3]
### ic-add0-eq
proc f {} { set r {}; foreach y {0x10 010 1.0} { lappend r [expr {($y + 0) eq $y}] }; set x 0x10; set q [expr {($x + 0) eq "16"}]; puts $r$q }
f
### ic-neg-cmp
proc f {a b} { if {!($a < $b)} {puts ge} else {puts lt} }
f 1 2; f 2 1; f abc abd; f 1 abc; f 1 1
### ic-dneg
proc f {a} { set r [expr {!!$a}]; puts $r; set r [expr {!!($a > 1)}]; puts $r; set r [expr {~~$a}]; puts $r }
f 5; f 0
### ic-and
proc f {a b} { set r [expr {$a && 1}]; puts $r; set r [expr {$a || 0}]; puts $r; set r [expr {$a && 0}]; puts $r; set r [expr {$a || 1}]; puts $r}
f 5 1; f 0 1; f yes 1
### ic-and-err
proc f {a} { set r [expr {$a && 0}]; return $r }
proc g {a} { set r [expr {$a || 1}]; return $r }
proc h {a} { set r [expr {$a && 1}]; return $r }
proc i {a} { if {$a && 0} {return y}; return n }
proc j {a} { if {$a || 1} {return y}; return n }
foreach p {f g h i j} {puts [catch {$p abc} m]$m}
### ic-demorgan
proc f {a b} { set r [expr {!($a && $b)}]; puts $r; if {!($a || $b)} {puts none} }
f 1 0; f 0 0; f yes no; puts [catch {f abc 1} m]$m
### ic-reassoc
proc f {a} { set r [expr {$a + 1 + 2}]; puts $r; set r [expr {$a * 2 * 3}]; puts $r; set r [expr {$a - 1 - 2}]; puts $r}
f 5; f 1.5; f 0.1; f 1e16; f 9223372036854775807
### ic-mod
proc f {a} { set r [expr {$a % 8}]; return $r }
puts [f 9]; puts [f -3]; puts [catch {f 1.5} m]$m; puts [catch {f abc} m]$m
### ic-pow
proc f {a} { set r [expr {$a ** 2}]; return $r }
if {[info tclversion] > 8.4} {puts [f 9]; puts [f 1.1]; puts [catch {f abc} m]$m}
### ic-strlen
proc f {a} { if {[string length $a] == 0} {puts e} else {puts n}; if {[string length $a] > 0} {puts n}; if {[string length "$a x"] != 0} {puts z}; if {![string length $a]} {puts e} }
f ""; f a; f " "
### ic-strlen2
proc f {a} { if {[string length x$a] == 0} {puts e} else {puts n}; if {[string length {}] == 0} {puts E}; if {[string length abc] == 0} {puts E} else {puts N} }
f ""; f a
### ic-streq
proc f {a} { if {$a == "abc"} {puts y} else {puts n}; if {$a != "a b"} {puts y}; if {"" == $a} {puts E}; if {$a == "yes"} {puts Y}; if {$a == " 1"} {puts sp} }
f abc; f "a b"; f ""; f 1; f yes; f 1.0
### o115-if
proc f {a} { if {[expr {$a}]} {puts y} else {puts n}; if {[expr "$a"]} {puts y}; while {[expr {$a}]} {set a 0} }
f 1; f 0
### o115-if-bare
proc f {a} { if {[expr $a]} {puts y} else {puts n} }
f 1; f "1 > 2"; f {$a > 5}
### o115-if-q
proc f {a} { if {[expr "$a"]} {puts y} else {puts n} }
f 1; f "1 > 2"
### o115-multiword
proc f {a b} { if {[expr {$a} + {$b}]} {return y} else {return n} }
puts [f 1 2]; puts [f 1 -1]
proc g {a b} { expr {[expr {$a} + {$b}]} }
puts [g 1 2]
### o115-multiq
proc f {a b} { expr {[expr "$a" + "$b"]} }
puts [f 1 2]
### o115-semi
proc f {a b} { expr {[expr {$a}; expr {$b}]} }
puts [f 1 2]
### o115-ret
proc f {a} { return [expr {[expr $a]}] }
puts [f "1 + 2"]; puts [f {3 > 2 ? 7 : 8}]
### o115-arg
proc f {a} { puts [expr {[expr $a]}] }
f 2; f "1 + 2"
### o115-arg3
proc f {a} { puts [expr {[expr {$a} + 1]}] }
f 2
### o115-bs
proc f {a} { puts [expr {[expr "\"$a\""]}]; puts [expr {[expr {"$a"}]}]; puts [expr {[expr {"\t$a"}]}] }
f x
### o115-set
proc f {a} { set r [expr {[expr $a]}]; return $r }
puts [f "1 + 2"]
### o115-nested-mid
proc f {a b} { set r [expr {2 * [expr $a] + [expr {$b + 1}]}]; if {2 * [expr {$a + $b}] == 6} {puts six}; return $r }
puts [f 1 2]
### o115-str
proc f {a} { return [expr {[expr {$a ? "0x10" : " 7 "}]}] }
proc g {a} { return [expr {[expr {$a}]}] }
puts <[f 1]>; puts <[f 0]>; puts <[g 0x10]>; puts <[g { 5 }]>; puts <[g abc]>
### o101-return
proc a {} { return [expr {"a b"}] }
proc b {} { return [expr {"-code"}] }
proc c {} { return [expr {"\{"}] }
proc d {} { return [expr {"a;b"}] }
proc e {} { return [expr {""}] }
proc g {} { return [expr {"\$x"}] }
proc h {} { return [expr {1 ? "a\"b" : 2}] }
foreach p {a b c d e g h} {puts <[$p]>}
### o101-set
proc a {} { set v [expr {"a b"}]; set w [expr {"#x"}]; set u [expr {"\{"}]; return "$v$w$u" }
puts [a]
### o101-args
puts [list [expr {"a b"}] [expr {"\{"}] x[expr {"a b"}]y [expr {"\\"}]]
### o101-interp
puts "[expr {"\$x"}] [expr {"\[y\]"}] [expr {"\\n"}] [expr {"\""}]"
### o101-hash
puts [expr {"#a"}]; puts [expr {"{*}x"}]; puts [expr {"{a b} c"}]; puts [expr {"a"}] ;# c
### o101-cond
if {[expr {"a b"}] eq "a b"} {puts y} else {puts n}
puts [string length [expr {"a b"}]]
### o100-quoted
proc f {} { set l "a b"; puts [list $l "x$l" x$l $l$l]; set m "\$z"; puts [list $m "x$m" x$m]; set b "a\\nb"; puts [list $b "x$b" x$b]; set q "a\"b"; puts [list $q "x$q" x$q]; set e {}; puts [list $e "x$e" x$e] }
f
### o100-close
proc f {} { set l "\}"; puts $l; puts "<$l>"; puts x$l }
f
### o100-top-brace
set k "a\{b"
puts $k
puts "<$k>"
puts x$k
if {$k eq "a"} {puts z} else {puts "$k"}
### o100-if-brace
proc f {a} { set k "a\{b"; if {$a eq $k} {puts z} else {puts n} }
f "a\{b"
### o100-set-brace
proc f {a} { set k "a\{b"; set r [expr {$a eq $k}]; return $r }
puts [f "a\{b"]
### o100-br2
proc f {} { set l "a\}b\{c"; puts $l; puts [list $l]; puts [string length $l]; return $l }
puts [f]
### o100-ret
proc f {} { set l {a b}; return $l }
proc g {} { set l {a b}; return "$l" }
proc h {} { set l {}; return $l }
proc i {} { set l "-code"; return $l }
proc j {} { set l "\{"; return $l }
puts [f][g][h]<[i]>[j]
### o100-expr
proc f {a} { set l "a b"; if {$a eq $l} {puts y}; set d {$q}; if {$a ne $d} {puts y2}; set r [expr {$a eq $d ? 1 : 2}]; puts $r; set b {[x]}; if {$a eq $b} {puts bb}; set n "\n"; if {$a eq $n} {puts nl} ; set bs "a\\b"; if {$a eq $bs} {puts bs}}
f "a b"; f {$q}; f {[x]}; f "\n"; f "a\\b"
### o100-expr-num
proc f {a} { set l "010"; if {$a eq $l} {puts y}; set m 1.0; if {$a eq $m} {puts m}; set n " 1"; if {$a eq $n} {puts n}; set o 1e3; if {$a eq $o} {puts o}; set t true; if {$a eq $t} {puts t}; if {$t} {puts T}}
f 010; f 1.0; f " 1"; f 1e3; f true
### o100-eval
proc f {} { set l {puts hi}; eval $l; set c puts; $c x; set d {puts y}; catch {$d} m; puts $m; uplevel 0 $l }
f
### o100-foreach
proc f {} { set l {a {b c} d}; foreach x $l {puts $x}; puts [lindex $l 1]; set n 1; puts [lindex $l $n]; puts [llength $l] }
f
### o100-global
set l {a b}
puts $l
puts "$l"
if {$l eq "a b"} {puts y}
### o100-glob-switch
proc f {} { set l {a b}; switch -glob -- $l {a* {puts A} default {puts D}}; set k -x; switch -- $k {-x {puts X} default {puts D}} }
f
### o100-expr-unbraced
proc f {} { set l {1 + 2}; puts [expr $l]; puts [expr "$l * 2"]; puts [expr $l * 2]; set s {"a b"}; puts [expr $s]; set r [expr $l * 2]; puts $r; if $l {puts y} }
f
### o100-expr-neg
proc f {a} { set n -1; if {$a - $n == 3} {puts y}; set r [expr {$a -$n}]; puts $r; set r [expr {-$n + $a}]; puts $r; set r [expr {- $n + $a}]; puts $r }
f 2
### o100-elem
proc f {} { set a(x) {p q}; puts $a(x); puts "$a(x)"; set i x; puts $a($i); puts "<$a($i)>" }
f
