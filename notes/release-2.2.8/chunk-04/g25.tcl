### d1
proc f {} {if {1} {puts a \
}}
f
### d1b
proc f {} {if {1} {puts a \
}; puts b}
f
### d3
set x G
proc f {n} {if {$n == 0} {set x 5; return $x}; global x; return [f [expr {$n-1}]]}
puts [f 2],$x
### d3b
namespace eval N {variable x G; proc f {n} {if {$n == 0} {set x 5; return $x}; variable x; return [f [expr {$n-1}]]}}
puts [N::f 2],$N::x
### d4
proc f {n} {if {$n == 0} {return [catch {puts $z}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### d4b
proc f {n} {if {$n == 0} {return [catch {expr {$z}}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### d4c
proc f {n} {if {$n == 0} {if {[catch {if {$z} {}}]} {return un}; return set}; set z 1; f [expr {$n-1}]}
puts [f 3]
### d5
proc f {n} {if {$n == 0} {return [info lev]}; f [expr {$n-1}]}
puts [f 3]
### d5b
proc lv {} {info lev}
proc f {n} {if {$n == 0} {return [lv]}; f [expr {$n-1}]}
puts [f 3]
### d5c
proc f {n} {if {$n == 0} {return [lsort [info loc]]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### d6
proc w args {puts enter}
proc f {n} {if {$n == 0} {return z}; return [f [expr {$n-1}]]}
trace add execution f enter w
f 2
### d7
proc f {{{a b}} n} {if {$n == 0} {return ${a b}}; f 1 [expr {$n-1}]}
puts [f 9 2]
### d8
proc f {a c} {set b [expr {1/$a}]; if {$c} {puts $b}; return ok}
puts [catch {f 0 0} m]$m
### d10
proc f {c} {set a2 1; set a [expr {(($a > $c) && 0)}]; puts $a}
puts [catch {f 1} m]$m
### pkg
package require Tcl
proc gcd {a b} {if {$b == 0} {return $a}; return [gcd $b [expr {$a % $b}]]}
puts [gcd 12 18]
### err
proc fact {n {a 1}} {if {$n < 0} {return -code error "bad n"}; if {$n == 0} {return $a}; return [fact [expr {$n-1}] [expr {$a*$n}]]}
puts [fact 5][catch {fact -1} m]$m
### brk
proc f {n} {if {$n == 0} {return -code break}; return [f [expr {$n-1}]]}
foreach i {1 2} {puts $i[catch {f 2} m]$m}
### lvl
proc f {n} {if {$n == 0} {return -level 2 q}; return [f [expr {$n-1}]]}
proc h {} {f 2; return r}
puts [h]
### glob
set g 0
proc f {n} {global g; incr g; if {$n == 0} {return $g}; return [f [expr {$n-1}]]}
puts [f 2]
### comp
proc up {} {uplevel 1 {set k 5}}
proc f {n} {set c up; if {$n == 0} {return [info exists k]}; $c; return [f [expr {$n-1}]]}
puts [f 2]
### sub
proc f {n w} {if {$n == 0} {return [info $w]}; return [f [expr {$n-1}] $w]}
puts [f 2 level]
### list
package require Tcl
proc walk {l {acc {}}} {if {[llength $l] == 0} {return $acc}; set h [lindex $l 0]; return [walk [lrange $l 1 end] [concat $h $acc]]}
puts [walk {a b c}]
