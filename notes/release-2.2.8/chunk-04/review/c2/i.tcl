### rd_catch_expr
proc f {n} {if {$n == 0} {return [catch {expr {$z}}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_catch_expr_stmt
proc f {n} {if {$n == 0} {catch {expr {$z}} m; return $m}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_catch_cond
proc f {n} {if {$n == 0} {if {[catch {expr {$z}}]} {return bad}; return ok}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_catch_set
proc f {n} {if {$n == 0} {return [catch {puts $z}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_catch_incr
proc f {n} {if {$n == 0} {return [catch {set y $z}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_catch_if
proc f {n} {if {$n == 0} {return [catch {if {$z} {}}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_catch_while
proc f {n} {if {$n == 0} {return [catch {while {$z > 5} {}}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_catch_foreach
proc f {n} {if {$n == 0} {return [catch {foreach a $z {}}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_if_sub
proc f {n} {if {$n == 0} {return [if {[info exists z]} {set z} else {list none}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_sub_expr
proc f {n} {if {$n == 0} {return [list [catch {expr {$z+1}} m] $m]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_try
proc f {n} {if {$n == 0} {return [try {expr {$z}} on error {} {list e}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### rd_err
proc f {n} {if {$n == 0} {return [expr {$z}]}; set z 1; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### rd_err2
proc f {n} {if {$n == 0} {expr {$z}} else {set z 1; f [expr {$n-1}]}}
puts [catch {f 3} m]:$m
### abbr_exists
proc f {n} {if {$n == 0} {return [info ex z]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### abbr_locals
proc f {n} {if {$n == 0} {return [info loc]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### abbr_vars
proc f {n} {if {$n == 0} {return [info var]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### abbr_frame
proc f {n} {if {$n == 0} {return [info fr]}; f [expr {$n-1}]}
puts [f 3]
### abbr_level_callee
proc lv {} {info lev}
proc f {n} {if {$n == 0} {return [lv]}; f [expr {$n-1}]}
puts [f 3]
### abbr_level_tail
proc f {n} {if {$n == 0} {puts [info leve]} else {f [expr {$n-1}]}}
f 3
### abbr_level_stmt
proc f {n} {if {$n > 0} {f [expr {$n-1}]} else {info leve}}
puts [f 3]
### abbr_nsupvar
namespace eval q {variable x 9}
proc f {n} {if {$n == 0} {return [info exists x]}; if {$n == 1} {namespace upv q x x}; f [expr {$n-1}]}
puts [f 3]
### abbr_trace
proc w args {puts w}
proc f {n} {if {$n == 1} {return [set n]}; if {$n == 3} {trace add var n write w}; set n $n; f [expr {$n-1}]}
puts [f 3]
### abbr_trace_unset
proc w args {puts w}
proc f {n} {if {$n == 1} {return [set n]}; trace add var n unset w; f [expr {$n-1}]}
puts [f 3]
### abbr_dict_append
proc f {n} {dict app d k v; if {$n == 0} {return $d}; f [expr {$n-1}]}
puts [f 3]
### abbr_array
proc f {n} {if {$n == 0} {return [array si z]}; set z($n) 1; f [expr {$n-1}]}
puts [f 3]
### trace_exec_mult
set c 0
proc cnt args {incr ::c}
proc f {n} {if {$n == 0} {return z}; f [expr {$n-1}]}
trace add execution f enter cnt
f 3
puts $c
### trace_exec_step
set c 0
proc cnt args {incr ::c}
proc f {n} {if {$n == 0} {return z}; f [expr {$n-1}]}
trace add execution f enterstep cnt
f 3
puts [expr {$c > 6}]
### trace_exec_old
set c 0
proc cnt args {incr ::c}
proc f {n} {if {$n == 0} {return z}; return [f [expr {$n-1}]]}
trace add execution ::f {enter leave} cnt
f 3
puts $c
### link_late_upvar
proc f {n} {if {$n <= 0} {set y 1; return $y}; upvar #0 zz$n y; set y $n; f [expr {$n-1}]}
puts [catch {f 2} m]:$m,$zz1
### link_early_err
set x G
proc f {n} {if {$n > 0} {set x $n; puts $x; f [expr {$n-1}]} else {return [set ::x]}}
puts [f 2]
### link_after_store
set x G
proc f {n} {if {$n == 3} {set x loc; puts $x; return [f 2]}; global x; puts $x; if {$n == 0} {return z}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### link_after_unset
set x G
proc f {n} {if {$n == 0} {unset -nocomplain x; return [info exists ::x]}; global x; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### link_after_foreach
set x G
proc f {n} {if {$n == 0} {foreach x {1 2} {puts $x}; return ok}; global x; append x $n; f [expr {$n-1}]}
puts [catch {f 3} m]:$m$x
### link_after_catch
set x G
proc f {n} {if {$n == 0} {catch {error e} x; return $x}; global x; append x $n; f [expr {$n-1}]}
puts [catch {f 3} m]:$m$x
### link_after_append
set x G
proc f {n} {if {$n == 0} {append x q; return $x}; global x; append x $n; f [expr {$n-1}]}
puts [catch {f 3} m]:$m$x
### early_return_then_global
set count 0
proc visit {n} {if {$n == 0} {set msg done; return $msg}; global count; incr count; visit [expr {$n-1}]}
puts [visit 3]$count
