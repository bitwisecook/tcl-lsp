### acc
proc f {n} { lappend acc $n; if {$n == 0} {return $acc}; return [f [expr {$n-1}]] }
puts [f 3]
### exists
proc f {n} { if {$n == 0} {return [info exists seen]}; set seen 1; return [f [expr {$n-1}]] }
puts [f 2]
### level
proc f {n} { if {$n == 0} {return [info level]}; return [f [expr {$n-1}]] }
puts [f 3]
### level-cond
proc f {n} { if {$n == 0 || [info level] > 2} {return $n}; return [f [expr {$n-1}]] }
puts [f 5]
### level-quoted
proc f {n} { set x "a[info level]"; if {$n == 0} {return $x}; return [f [expr {$n-1}]] }
puts [f 3]
### locals
proc f {n} { if {$n == 0} {return [lsort [info locals]]}; set zz 1; return [f [expr {$n-1}]] }
puts [f 2]
### elem
proc f {n} { set a($n) 1; if {$n == 0} {return [array size a]}; return [f [expr {$n-1}]] }
puts [f 3]
### computed
proc f {n} { set v q$n; if {$n == 0} {return [info exists q1]}; set $v 1; return [f [expr {$n-1}]] }
puts [f 2]
### branchy
proc f {n} { if {$n == 2} {set k hi}; if {$n == 0} {return [catch {set k}]}; return [f [expr {$n-1}]] }
puts [f 3]
### foreach-empty
proc f {n l} { foreach v $l {}; if {$n == 0} {return [catch {set v}]}; return [f [expr {$n-1}] {}] }
puts [f 3 {1 2}]
### args
proc f {n args} { if {$n == 0} {return [llength $args]}; return [f [expr {$n-1}] "a b"] }
puts [f 3]
### args2
proc f {n args} { if {$n == 0} {return $args}; return [f [expr {$n-1}] {a b}] }
puts [f 1]
### default
proc f {n {k 5}} { if {$n == 0} {return $k}; return [f [expr {$n-1}] 7] }
puts [f 1][f 0]
### break
proc f {n} { if {$n == 1} {break}; if {$n == 0} {return x}; return [f [expr {$n-1}]] }
puts [catch {f 3} m]:$m
### continue
proc f {n} { if {$n == 1} {incr n -1; continue}; if {$n == 0} {return x}; return [f [expr {$n-1}]] }
puts [catch {f 3} m]:$m
### good
proc f {n acc} { set k [expr {$n * 2}]; if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc + $k}]] }
puts [f 3 0]
### good-gcd
proc gcd {a b} { if {$b == 0} {return $a}; return [gcd $b [expr {$a % $b}]] }
puts [gcd 12 18]
### global
proc f {n} { global g; incr g; if {$n == 0} {return $g}; return [f [expr {$n-1}]] }
puts [f 3]
### subst
proc f {n} { if {$n == 0} {return [subst {[info level]}]}; return [f [expr {$n-1}]] }
puts [f 3]
### eval
proc f {n} { eval {set w $n}; if {$n == 0} {return $w}; return [f [expr {$n-1}]] }
puts [f 3]
### helper-upvar
proc h {} { upvar 1 s s; if {![info exists s]} {set s 0}; incr s; return $s }
proc f {n} { set r [h]; if {$n == 0} {return $r}; return [f [expr {$n-1}]] }
puts [f 3]
### trace-unset
proc f {n} { if {$n == 0} {return done}; unset n; return [f 0] }
puts [f 3]
### dictset
if {[info tclversion] > 8.4} {
proc f {n} { dict set d $n 1; if {$n == 0} {return $d}; return [f [expr {$n-1}]] }
puts [f 3] }
### array-set
proc f {n} { array set a [list $n 1]; if {$n == 0} {return [array size a]}; return [f [expr {$n-1}]] }
puts [f 3]
### regexp
proc f {n} { regexp {^3} $n m; if {$n == 0} {return [info exists m]}; return [f [expr {$n-1}]] }
puts [f 3]
### foreach-good
proc f {n acc} { foreach v {1 2} {incr acc $v}; if {$n == 0} {return $acc}; return [f [expr {$n-1}] $acc] }
puts [f 3 0]
### global-good
proc f {n} { global g; if {$n == 0} {return [incr g]}; incr g; return [f [expr {$n-1}]] }
puts [f 3]
### tail-level
proc f {n} { if {$n == 0} {return "l[info level]"}; return [f [expr {$n-1}]] }
puts [f 3]
### catchmsg
proc f {n} { catch {error x$n} m; if {$n == 0} {return $m}; return [f [expr {$n-1}]] }
puts [f 3]
### cmdhead
proc f {n} { set c info; if {$n == 0} {return [$c level]}; return [f [expr {$n-1}]] }
puts [f 3]
### while-break
proc f {n} { set i 0; while {1} {incr i; if {$i > 3} {break}}; if {$n == 0} {return $i}; return [f [expr {$n-1}]] }
puts [f 3]
