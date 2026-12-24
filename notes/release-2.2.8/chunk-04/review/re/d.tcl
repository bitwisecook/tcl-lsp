### t1 return-code-break
proc f {n} {if {$n == 0} {return -code break}; return [f [expr {$n-1}]]}
foreach i {1 2} {puts [catch {f 2} m]$m}
puts [catch {foreach i {1 2} {f 2; puts $i}} m]$m
### t2 return-code-return
proc f {n} {if {$n == 0} {return -code return x}; return [f [expr {$n-1}]]}
proc g {} {f 2; return after}
puts [g]
### t3 bare tail code-return
proc f {n} {if {$n == 0} {return -code return x}; f [expr {$n-1}]}
proc g {} {f 1; return after}
puts [g]
### t4 helper level
proc h {} {return [info level]}
proc f {n} {if {$n == 0} {return [h]}; return [f [expr {$n-1}]]}
puts [f 3]
### t5 helper upvar 2
proc h {} {upvar 2 n x; if {[info exists x]} {return $x}; return none}
proc f {n} {if {$n == 0} {return [h]}; return [f [expr {$n-1}]]}
puts [f 3]
### t6 helper uplevel
proc h {} {uplevel 1 {info exists k}}
proc f {n} {if {$n == 0} {return [h]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t7 helper helper uplevel 2
proc h2 {} {uplevel 2 {info exists k}}
proc h {} {h2}
proc f {n} {if {$n == 0} {return [h]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t8 cond global
set k 0
proc f {n} {if {$n == 2} {global k}; set k $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]$m$k
### t9 local then global
set k 0
proc f {n} {if {$n == 2} {global k} else {}; set k $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m$k
### t10 array then scalar
proc f {n} {if {$n % 2} {set k 1} else {set k(a) 1}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t11 unset missing
proc f {n} {if {$n == 0} {return [catch {unset k}]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t12 array exists
proc f {n} {if {$n == 0} {return [array exists k]}; set k(a) 1; return [f [expr {$n-1}]]}
puts [f 3]
### t13 array names
proc f {n} {if {$n == 0} {return [array names k]}; set k(a) 1; return [f [expr {$n-1}]]}
puts [f 3]
### t14 unset nocomplain
proc f {n} {unset -nocomplain k; if {$n == 0} {return [info exists k]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t15 upvar arrays
set A(1) x; set A(2) y; set A(0) z
proc f {n} {upvar #0 A($n) v; append v $n; if {$n == 0} {return $v}; return [f [expr {$n-1}]]}
puts [f 2]; puts [lsort [array get A]]
### t16 variable
namespace eval N {variable v 1; proc f {n} {variable v; incr v; if {$n == 0} {return $v}; return [f [expr {$n-1}]]}}
puts [N::f 3]
### t17 variable cond
namespace eval N {variable v 1; proc f {n} {if {$n == 2} {variable v}; set v $n; if {$n == 0} {return $v}; return [f [expr {$n-1}]]}}
puts [catch {N::f 2} m]$m$N::v
### t18 foreach cond self list
proc f {n} {foreach v [list [info exists v]] {append r $v}; if {$n == 0} {return $v}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]$m
### t19
proc f {n} {foreach v [list [info exists v]] {puts $v}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]$m
### t20 foreach unset
proc f {n} {foreach v {1 2} {puts $v; }; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]$m
### t21 foreach, body var is set for array
proc f {n} {foreach v {1 2} {set v(1) 2}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]$m
### t22 dict for $c
proc f {n} {set c info; if {$n == 0} {dict for {a b} {level 1} {return [$c $a]}}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]$m
### t23 dict for bare $c
proc f {n} {set c uplevel; set k $n; if {$n == 0} {dict for {a b} {level 1} {$c 1 {puts [info exists k]}}}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]$m
### t24 loop inner
proc f {n} {foreach v {1 2} {if {$n > 0} {return [f [expr {$n-1}]]}}; return $n}
puts [f 3]
### t25 sites mid
proc f {n} {if {$n > 0} {return [f [expr {$n-1}]]}; return $n}
puts [f 3]
### t26 sites mid with dead
proc f {n} {if {$n > 0} {return [f [expr {$n-1}]]; puts dead}; return z$n}
puts [f 3]
### t27 site then ret
proc f {n} {if {$n == 0} {return z}; f [expr {$n-1}]; return q$n}
puts [f 3]
### t28 args default
proc f {n {k 5}} {if {$n == 0} {return $k}; return [f [expr {$n-1}] $n]}
puts [f 3]
### t29 defaults omitted
proc f {n {k 5}} {if {$n == 0} {return $k}; incr k; return [f [expr {$n-1}]]}
puts [f 3]
### t30 trace var
proc tr {args} {puts tr}
proc f {n} {trace add variable n write tr; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [f 3]
### t31 param array/unset by trace
proc f {n} {if {$n == 0} {return x}; unset n; return [f 0]}
puts [f 3]
### t32 param upvar
proc f {n} {upvar #0 G g; set g $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [f 3]$G
### t33 info vars
proc f {n} {if {$n == 0} {return [info vars k*]}; set kk 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t34 catch msg
proc f {n} {if {$n == 0} {return [catch {set kk} e]$e}; catch {set kk 1}; return [f [expr {$n-1}]]}
puts <[f 3]>
### t35 eval
proc f {n} {if {$n == 0} {return [eval {info exists kk}]}; set kk 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t36 expr exists
proc f {n} {if {$n == 0} {return [expr {[info exists kk] ? "y" : "n"}]}; set kk 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t37 while
proc f {n} {while {[info exists kk]} {return bad}; set kk 1; if {$n == 0} {return ok}; return [f [expr {$n-1}]]}
puts <[f 3]>
### t38 lassign
proc f {a b} {lassign [list $a] x y; if {$a == 0} {return $x.$y}; return [f [expr {$a-1}] $a]}
puts <[f 3 1]>
### t39 swap
proc f {a b} {if {$a == 0} {return $b}; return [f [expr {$a-1}] $a$b]}
puts <[f 3 1]>
### t40 namespace helper
namespace eval N {proc h {} {upvar 1 k k; info exists k}; proc f {n} {if {$n == 0} {return [h]}; set k 1; return [f [expr {$n-1}]]}}
puts <[N::f 3]>
### t41 imported helper
namespace eval N {proc h {} {upvar 1 k k; info exists k}; namespace export h}
namespace import N::h
proc f {n} {if {$n == 0} {return [h]}; set k 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t42 alias helper
proc h {} {upvar 1 k k; info exists k}
interp alias {} hh {} h
proc f {n} {if {$n == 0} {return [hh]}; set k 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t43 abs helper
proc h {} {upvar 1 k k; info exists k}
proc f {n} {if {$n == 0} {return [::h]}; set k 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t44 helper name path
namespace eval M {proc h {} {upvar 1 k k; info exists k}}
proc f {n} {if {$n == 0} {return [M::h]}; set k 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t45 helper via string in quoted
proc h {} {upvar 1 k k; info exists k}
proc f {n} {if {$n == 0} {return "a[h]b"}; set k 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t46 helper via expr quoted
proc h {} {upvar 1 k k; info exists k}
proc f {n} {if {$n == 0 && "[h]" eq "0"} {return y}; if {$n == 0} {return z}; set k 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t47 helper uses uplevel #1
proc h {} {uplevel #1 {info exists k}}
proc f {n} {if {$n == 0} {return [h]}; if {$n == 1} {set k 1};  return [f [expr {$n-1}]]}
puts <[f 3]>
### t48 errorstack-level
proc f {n} {if {$n == 0} {error boom}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t49 code error
proc f {n} {if {$n == 0} {return -code error boom}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t50 level 2 
proc f {n} {if {$n == 0} {return -level 2 boom}; return [f [expr {$n-1}]]}
proc g {} {f 2; return z}
puts [g]
### t51 code 5
proc f {n} {if {$n == 0} {return -code 5 boom}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t52 callback break
proc h {} {return -code break}
proc f {n} {if {$n == 1} {h}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t53 continue helper
proc h {} {return -code continue}
proc f {n} {if {$n == 1} {incr n -1; h}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t54 recursion limit
proc f {n} {if {$n == 0} {return x}; return [f [expr {$n-1}]]}
interp recursionlimit {} 50
puts [catch {f 100} m]$m
### t55 dict with
proc f {n d} {dict with d {}; if {$n == 0} {return [info exists k]}; return [f [expr {$n-1}] {}]}
puts [f 2 {k 1}]
### t56 try finally
proc f {n} {try {if {$n == 0} {return x}; return [f [expr {$n-1}]]} finally {puts $n}}
puts [f 2]
### t57 catch tail
proc f {n} {if {$n == 0} {error x}; catch {return [f [expr {$n-1}]]} m; return $m$n}
puts [catch {f 3} m]$m
### t58 good
proc f {n acc} {if {$n == 0} {return $acc}; set k [expr {$n*2}]; if {$k > 3} {set z big} else {set z small}; return [f [expr {$n-1}] $acc$z]}
puts [f 3 {}]
### t59 return word
proc f {n} {if {$n == 0} {return z}; return "[f [expr {$n-1}]]"}
puts [f 3]
### t60 coroutine/yield
proc f {n} {if {$n == 0} {return done}; yield $n; return [f [expr {$n-1}]]}
puts [coroutine c f 3]; puts [c]; puts [c]; puts [c]
### t61 namespace upvar
namespace eval N {variable a 1; variable b 2}
proc f {n} {if {$n == 1} {namespace upvar N a v} ; set v $n; if {$n == 0} {return $v}; return [f [expr {$n-1}]]}
puts [catch {f 1} m]$m$N::a$N::b
### t62 return-options
proc f {n} {if {$n == 0} {return -code break}; f [expr {$n-1}]}
puts [catch {foreach i {1 2} {f 2; puts $i}} m]$m
### t63 rename
proc f {n} {if {$n == 2} {rename f g; proc f n {return new$n}}; if {$n == 0} {return z}; return [f [expr {$n-1}]]}
puts [f 3]
### t64 static-ish vwait
proc f {n} {if {$n == 0} {return [info exists ::done]}; after 1 {set ::done 1}; vwait ::done; return [f [expr {$n-1}]]}
puts [f 2]
### t65 incr local
proc f {n} {incr c; if {$n == 0} {return $c}; return [f [expr {$n-1}]]}
puts [f 3]
### t66 scan/gets/regexp partial write
proc f {n} {if {[scan $n "%d %d" a b] == 2} {return x}; if {$n eq "0"} {return [info exists b]}; if {$n == 1} {scan "1 2" "%d %d" a b}; return [f [expr {$n-1}]]}
puts [f 3]
### t67 set k; read via name
proc f {n} {if {$n == 0} {return [set k]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t68 string-subst
proc f {n} {if {$n == 0} {return [subst {$k}]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t69 expr unbraced
proc f {n} {if {$n == 0} {return [expr \$k+1]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t70 lsort -command helper
proc cmp {a b} {upvar 1 k k; return [info exists k]}
proc f {n} {if {$n == 0} {return [lsort -command cmp {b a}]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### t71 helper called through eval list
proc h {} {upvar 1 k k; return [info exists k]}
proc f {n} {if {$n == 0} {return [time h 1; list]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
