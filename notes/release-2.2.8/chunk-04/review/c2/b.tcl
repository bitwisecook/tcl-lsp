### local_scalar_then_global
set x G
proc f {n} {if {$n > 0} {set x $n; puts $x; return [f [expr {$n-1}]]}; global x; return $x}
puts [catch {f 2} m]:$m
### local_scalar_then_variable
namespace eval q {variable x G; proc f {n} {if {$n > 0} {set x $n; puts $x; return [f [expr {$n-1}]]}; variable x; return $x}}
puts [catch {q::f 2} m]:$m
### local_scalar_then_array
proc f {n} {if {$n > 0} {set a(1) $n; puts $a(1); return [f [expr {$n-1}]]}; set a 5; puts $a; return $a}
puts [catch {f 2} m]:$m
### array_then_scalar_incr
proc f {n} {if {$n > 0} {set a(1) $n; puts $a(1); return [f [expr {$n-1}]]}; incr a; puts $a; return $a}
puts [catch {f 2} m]:$m
### scalar_then_array
proc f {n} {if {$n > 0} {set a $n; puts $a; return [f [expr {$n-1}]]}; set a(1) 3; return [array size a]}
puts [catch {f 2} m]:$m
### scalar_then_array2
proc f {n} {if {$n > 0} {set a $n; puts $a; return [f [expr {$n-1}]]}; array set a {1 2}; return $a(1)}
puts [catch {f 2} m]:$m
### array_foreach
proc f {n} {if {$n > 0} {set a(1) $n; puts $a(1); return [f [expr {$n-1}]]}; foreach a {1 2} {puts $a}; return ok}
puts [catch {f 2} m]:$m
### array_foreach_separate
proc f {n} {if {$n > 0} {array set a {1 2}; return [f [expr {$n-1}]]}; foreach a {1 2} {puts $a}; return ok}
puts [catch {f 2} m]:$m
### global_param_like
set g 0
proc f {n} {global g; incr g; if {$n == 0} {return $g}; f [expr {$n-1}]}
puts [catch {f 2} m]:$m
### global_list_late
proc f {n} {if {$n <= 0} {set t end; return $t}; global t; set t mid$n; f [expr {$n-1}]}
puts [catch {f 2} m]:$m,$t
### trace_on_global
proc f {n} {if {$n <= 0} {return x}; global t; set t mid$n; f [expr {$n-1}]}
puts [catch {f 2} m]:$m,$t
### upvar0_first
proc f {n} {if {$n <= 0} {set y 1; return $y}; upvar #0 zz y; set y $n; f [expr {$n-1}]}
puts [catch {f 2} m]:$m,$zz
### nsupvar
namespace eval q {variable x 9}
proc f {n} {if {$n <= 0} {set y 1; return $y}; namespace upvar q x y; set y $n; f [expr {$n-1}]}
puts [catch {f 2} m]:$m,$q::x
