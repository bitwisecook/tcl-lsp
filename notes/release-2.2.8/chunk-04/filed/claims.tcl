### A2-retcode
proc g {} {f 2; return after}
proc f {n} {if {$n == 0} {return -code return x}; return [f [expr {$n-1}]]}
puts [g]
### A3-level
proc g {} {f 2; return z}
proc f {n} {if {$n == 0} {return -level 2 boom}; return [f [expr {$n-1}]]}
puts [catch {g} m]:$m
### Bb-infolevel
proc h {} {return [info level]}
proc f {n} {if {$n == 0} {return [h]}; return [f [expr {$n-1}]]}
puts [f 3]
### Bc-condglobal
set k 0
proc f {n} {if {$n == 2} {global k}; set k $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m:$k
### Bd-subst
proc f {n} {if {$n == 0} {return [subst {$k}]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### Bd-expresc
proc f {n} {if {$n == 0} {return [expr \$k+1]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### Be-hbreak
proc h {} {return -code break}
proc f {n} {if {$n == 1} {h}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### Be2-qualbreak
proc f {n} {if {$n == 1} {::break}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### Bf-lsortcmd
proc cmp {a b} {upvar 1 k k; if {[info exists k]} {return -1}; return [string compare $a $b]}
proc f {n} {if {$n == 0} {return [lsort -command cmp {b a}]}; set k 1; return [f [expr {$n-1}]]}
puts [f 2]
### Bg-alias
proc h {} {upvar 1 k k; info exists k}
interp alias {} hh {} h
proc f {n} {if {$n == 0} {return [hh]}; set k 1; return [f [expr {$n-1}]]}
puts [f 2]
### Bh-trace
proc tr args {puts tr}
proc f {n} {if {$n == 0} {return x}; trace add variable n write tr; return [f [expr {$n-1}]]}
puts [f 3]
### B-upvar2
proc h {} {upvar 2 n x; if {[info exists x]} {return $x}; return none}
proc f {n} {if {$n == 0} {return [h]}; return [f [expr {$n-1}]]}
puts [f 2]
### B-foreachinfo
proc f {n} {if {$n == 0} {return x}; foreach v [list [info exists v]] {puts $v}; return [f [expr {$n-1}]]}
puts [f 3]
### B2-quotedcond
proc p {} { set b 1; foreach i {1 2} { if "$b == 2" break; puts $i } }
p
### B2-quotedelseif
proc p {} { set b 1; foreach i {1 2} { if {$i > 5} {puts q} elseif "$b == 2" continue; puts $i } }
p
### B3-deadwhile
proc p {} { return ok; while {[incr w] < 3} { puts x } }
puts [catch p m]$m
### B3-deadwhile-nested
proc p {} { for {set i 0} {$i < 1} {incr i} { foreach q {1} { puts [catch {puts $zz}]; continue; while {[incr w] < 3} {puts x} } }; return ok }
puts [catch p m]$m
### B4-tryok
proc p {} {
 try {
  set n 2
  if {$n > 5} {puts x}
 } on ok {r} {puts <$r>}
 return q
}
puts [p]
### B4-tryset
proc p {} {try {puts a; set n 2} on ok {r} {puts <$r>}}
p
### B5-esc
if {1} {puts a\ }
puts b
### C-uplevelexists
proc h {} {uplevel 1 {info exists k}}
proc f {n} {set r [h]; set k 1; if {$n == 0} {return $r}; return [f [expr {$n-1}]]$r}
puts [f 2]
### C-uplevelexists2
proc f {n} {if {$n == 0} {return [uplevel 1 {info exists k}]}; set k 1; set r [f [expr {$n-1}]]; return $r}
puts [f 2]
### C-uplevelexists3
proc f {n} {if {$n == 0} {return [uplevel 1 {info exists k}]}; set k 1; return [f [expr {$n-1}]]}
puts [f 2]
### P2-strlen-semi
proc p {a} {if {[string length $a;] == 0} {return e}; return f}
puts [p {}][p b]
### P2-strlen-bsnl
proc p {a} {if {[string length $a \
] == 0} {return e}; return f}
puts [p {}][p b]
### P2-strlen-comment
proc p {a} {if {[string length $a
# hi
] == 0} {return e}; return f}
puts [p {}][p b]
### P2-strlen-renamed
rename string sold
proc string args {return 0}
proc p {a} {if {[string length $a] == 0} {return e}; return f}
puts [p {}][p b]
### P3-neg
proc p {a} {
    set x -1.50
    if {$a ne $x} {puts yes} else {puts no}
}
p -1.50; p -1.5
### P3-neghex
proc p {a} {set x -0x10; return [expr {$a eq $x}]}
puts [p -0x10][p -16]
### P3-nl
proc p {a} {set x "5\n"; return [expr {$a eq $x}]}
puts [p "5\n"][p 5]
### P3-sp
proc p {a} {set x " 5 "; return [expr {$a eq $x}][expr {$a ne $x}]}
puts [p " 5 "][p 5]
### P3-plus-lt
proc p {a} {set x +5; return [expr {$a < $x}]}
puts [p ,a][p 4]
### P4-ternary
proc p {c y} {
    if {$c} {set x 0x10} else {set x 010}
    set r [expr {($y ? $x + 0 : 3) eq "16"}]
    puts $r
}
p 1 1; p 0 1
### P4-lt
proc p {c} {if {$c} {set x 010} else {set x 9}; return [expr {($x + 0) < "2x"}]}
puts [p 1][p 0]
### P5-unset
proc p {} {set a 5; unset a; if {$a && 0} {return a}; return b}
puts [catch p m]:$m
### P5-or
proc p {} {set a 5; unset a; if {$a || 1} {return a}; return b}
puts [catch p m]:$m
### P5-mul
proc p {} {set a 5; unset a; return [expr {$a * 0}]}
puts [catch p m]:$m
### P5-eq
proc p {} {set a 5; unset a; return [expr {$a == $a}]}
puts [catch p m]:$m
### P5-cond
proc p {c} {set a 5; if {$c} {unset a}; return [expr {$a && 0}]}
puts [catch {p 1} m]:$m
### P7-ctrlz
proc p {} {set l "a\x1ab"; return "x$l"}
puts [string length [p]]
### P7-cr
proc e x {binary scan $x H* h; puts $h}
proc p {} {set l "a\rb"; e "x$l"; e $l; e [expr {"a\rb"}]}
p
### P7-foreach
proc p {} {set l "a\x1ab"; foreach q $l {puts [string length $q]}}
p
### P8-inlist
proc p {} {set k "a \{ b"; if {1 in $k} {return y}; return n}
puts [catch p m]:$m
### P8-ni
proc p {} {set k "a \{ b"; if {1 ni $k} {return y}; return n}
puts [catch p m]:$m
### C21-trailbs
proc f {} {if {1} {puts a \
}}
f
### C21-trailbs2
proc f {} {if {1} {puts a \
}; puts b}
f
### C22-for
proc f {c} {for {set z 0} {$z < 2} {incr z} { puts $c; break }; return}
f 3
### C23-global
set x G
proc f {n} {if {$n == 0} {set x 5; return $x}; global x; return [f [expr {$n-1}]]}
puts [f 2],$x
### C24-catchread
proc f {n} {if {$n == 0} {return [catch {puts $z}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### C24-catchwhile
proc f {n} {if {$n == 0} {return [catch {while {$z > 5} {}}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### C24-try
proc f {n} {if {$n == 0} {return [try {expr {$z}} on error {} {list E}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### C25-infolev
proc f {n} {if {$n == 0} {return [info lev]}; f [expr {$n-1}]}
puts [f 3]
### C25-helper
proc lv {} {info lev}
proc f {n} {if {$n == 0} {return [lv]}; return [f [expr {$n-1}]]}
puts [f 3]
### C25-infovar
proc f {n} {if {$n == 0} {return [lsort [info var]]}; set q 1; f [expr {$n-1}]}
puts [f 3]
### C26-exectrace
proc w args {puts enter}
proc f {n} {if {$n == 0} {return z}; return [f [expr {$n-1}]]}
trace add execution f enter w
f 2
### C26-leave
proc w args {puts leave}
proc g {n} {puts g$n; return $n}
proc f {n} {puts f$n; return [g $n]}
trace add execution f leave w
f 2
### C27-parname
proc f {{{a b}} n} {if {$n == 0} {return ${a b}}; f 1 [expr {$n-1}]}
puts [f 9 2]
### C29-3368
package require Tcl
proc f {p} {puts p$p; if {$p <= 0} {return done}; set p 1; return [f [expr {$p-1}]]}
puts [f 3]
### C210-o110
proc p {} {set c 1; set a [expr {(($a > $c) && 0)}]; return $a}
puts [catch p m]:$m
### C210-o110b
proc p {c} {if {$c} {set z 1}; set r [expr {(($z > $c) && 0)}]; return $r}
puts [catch {p 0} m]:$m
### D1-assign
proc f {p} {if {$p <= 0} {return $b}; set b [string length abcde]; puts x$b}
puts [catch {f 0} m]:$m; f 1
### D1-r
proc f {p} {set r [string length abc]; if {$p} {return $b}; set b 5; return $b$r}
puts [catch {f 1} m]:$m
### D1-method
oo::class create C {method f {p} {if {$p <= 0} {return $b}; set b [string length abcde]; return x$b}}
puts [catch {[C new] f 0} m]:$m
### D4-bsnl
proc f {} {set {a\
b} 1; append {a\
b} 2; puts [set {a b}]}
f
### D5-brace
proc f {} {set "a{b" 1; append "a{b" 2; puts [set "a{b"]; puts "}}}"}
f
### D6-esc
proc f {} {set my\ var 1; puts ${my var}}
f
### D6-hex
proc f {} {set \x61 1; append a 2; puts $a}
f
### S-shadowstring
namespace eval n {proc string args {return 0}; proc p {a} {if {[string length $a] == 0} {return e}; return f}}
puts [n::p {}][n::p b]
### S-infinite
proc f {n} {return [f [expr {$n+1}]]}
puts [catch {f 1}]
