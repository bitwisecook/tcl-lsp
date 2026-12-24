### s1 static passthrough const from caller
proc show {} {uplevel 1 {puts $k}}
proc q {} {set k 1; show}
proc r {} {set k 2; show}
q; r
### s2 static dead store
proc reset {} {uplevel 1 {set k 0; puts a}}
proc q {} {set k 1; reset; return 5}
proc r {} {reset; return $k}
puts [q][r]
### s3
proc chk {} {uplevel 1 {if {$k > 3} {puts big} else {puts small}}}
proc q {} {set k 1; chk}
proc r {} {set k 7; chk}
q; r
### s4
proc chk {} {
    uplevel 1 {
        set n [expr {$k * 2}]
        puts $n
    }
}
proc q {} {set k 1; chk}
proc r {} {set k 7; chk; return $n}
q; r
### t7 
proc h2 {} {uplevel 2 {info exists k}}
proc h {} {h2}
proc f {n} {if {$n == 0} {return [h]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t7b
proc h2 {} {upvar 2 k k; info exists k}
proc h {} {return [h2]}
proc f {n} {if {$n == 0} {return [h]}; set k 1; puts $k; return [f [expr {$n-1}]]}
puts [f 3]
### t41 
namespace eval N {proc hz {} {upvar 1 k k; info exists k}; namespace export hz}
namespace import N::hz
proc f {n} {if {$n == 0} {return [hz]}; set k 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### t72 callback in list
proc cbk {a} {upvar 1 k k; info exists k}
proc f {n} {if {$n == 0} {return [eval [list cbk 1]]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t73 trace write param foreign
proc f {n} {if {$n == 0} {return [trace info variable k]}; set k 1; trace add variable k write foo; return [f [expr {$n-1}]]}
proc foo args {}
puts [f 3]
### t74 regsub -command / callbacks
proc cbk {a} {upvar 1 k k; info exists k}
proc f {n} {if {$n == 0} {set c cbk; return [{*}$c 1]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t75 exists k in catch cond
proc f {n} {if {$n == 0} {if {[catch {set j $k}]} {return no}; return $j}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t76 uplevel recursion
proc f {n} {if {$n == 0} {return [uplevel 1 {info exists k}]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t77 upvar then param rel
proc f {n} {upvar 1 n m; if {$n == 0} {return $m}; return [f [expr {$n-1}]]}
set n 9
puts [f 3]
### t78 subst quoted
proc f {n} {if {$n == 0} {return [catch {subst {$k}}]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### t79 after changes via lset
proc f {n} {if {$n == 3} {set k {1 2}}; if {$n == 0} {return [catch {lset k 0 5}]}; return [f [expr {$n-1}]]}
puts [f 3]
### t80 dict incr
proc f {n} {dict incr d a; if {$n == 0} {return $d}; return [f [expr {$n-1}]]}
puts [f 3]
### t81 while loop with set in body
proc f {n} {while {$n > 5} {set k 1; incr n -1}; if {$n == 0} {return [info exists k]}; return [f [expr {$n-1}]]}
puts [f 7]
### t82 switch branches
proc f {n} {switch $n {2 {set k 1} default {}}; if {$n == 0} {return [info exists k]}; return [f [expr {$n-1}]]}
puts [f 3]
### t83 array elem
proc f {n} {set a(k) $n; if {$n == 0} {return [lsort [array get a]]}; set a(j) 1; return [f [expr {$n-1}]]}
puts [f 3]
### t84 numeric upvar loop to local name
proc f {n} {upvar 0 n m; if {$m == 0} {return x}; return [f [expr {$m-1}]]}
puts [f 3]
### t85 upvar 0 differing
proc f {n} {upvar 0 v$n m; set m $n; if {$n == 0} {return [info exists v2]}; return [f [expr {$n-1}]]}
puts [f 3]
### t86 global per n
proc f {n} {global g$n; set g$n 1; if {$n == 0} {return [info exists g2]}; return [f [expr {$n-1}]]}
puts [f 3]
