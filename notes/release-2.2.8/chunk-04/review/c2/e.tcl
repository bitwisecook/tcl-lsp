### u_shared_prop
proc u {} {uplevel 1 {puts $q}}
proc f {} {set q 5; u; return}
f
### u_shared_two
proc u {} {uplevel 1 {puts $q; set q 7}}
proc f {} {set q 5; u; puts $q; return}
proc g {} {set q 6; u; puts $q; return}
f; g
### u_shared_expr
proc u {} {uplevel 1 {set r [expr {$q + 1}]}}
proc f {} {set q 5; u; puts $r; return}
proc g {} {set q 6; u; return}
f; puts [g]
### u_shared_if
proc u {} {uplevel 1 {if {$q > 5} {puts big} else {puts small}}}
proc f {} {set q 5; u; return}
proc g {} {set q 6; u; return}
f; g
### u_shared_if_one
proc u {} {uplevel 1 {if {$q > 5} {puts big} else {puts small}}}
proc f {} {set q 5; u; return}
f; set q 9; u
### u_last
proc u {} {uplevel 1 {set r 4}}
proc f {} {set q 5; u}
puts [f]
### u_arg_unsets
proc u {} {uplevel 1 {unset q}}
proc f {} {set q 5; u; puts [info exists q]}
f
### p_contline
proc rep {b} {uplevel 1 $b}
proc f {} {rep {set x 1; \
    puts $x; set y 2
    if {$x} {puts a} else {puts b}}; puts $x}
f
### p_contline2
proc rep {b} {uplevel 1 $b}
proc f {} {rep {
   set x [list a \
              b \
              c]
   set k 3
   puts $k,$x
   if {0} {puts no}
   set k 4
}; puts $k}
f
### p_top
proc rep {b} {uplevel 1 $b}
rep {
   set k 3
   puts $k
   if {0} {puts no}
   while {0} {puts never}
   set k 4
}
puts $k
### p_utf
proc rep {b} {uplevel 1 $b}
proc f {} {puts "é→"; rep {set k 3; puts "é$k"; if {0} {puts é}; set k 4}; return $k}
puts [string length [f]]
### p_nested
proc rep {b} {uplevel 1 $b}
proc f {} {rep {set k 3; rep {puts $k; set k 5; if {1} {puts in}}; puts $k}; return}
f
### p_nested_static
proc u {} {uplevel 1 {incr k}}
proc rep {b} {uplevel 1 $b}
proc f {} {rep {set k 3; u; puts $k}; return}
f
### p_static_nested
proc rep {b} {uplevel 1 $b}
proc u {} {uplevel 1 {rep {set k 3; puts $k}}}
proc f {} {set k 1; u; return $k}
puts [f]
### p_result
proc rep {b} {uplevel 1 $b}
proc f {} {rep {set k 3; set j 4}}
puts [f]
### p_result_captured
proc rep {b} {uplevel 1 $b}
proc f {} {set z [rep {set k 3; set j 4}]; puts $z; return}
f
### p_return
proc rep {b} {uplevel 1 $b}
proc f {} {rep {return 3}; puts after}
puts [catch {f} m]:$m
### p_break
proc rep {b} {uplevel 1 $b}
proc f {} {foreach i {1 2} {rep {if {$i == 1} ::break}; puts $i}}
puts [catch {f} m]:$m
### p_break2
proc rep {b} {uplevel 1 $b}
proc f {} {foreach i {1 2} {rep {eval break}; puts $i}}
puts [catch {f} m]:$m
### p_break3
proc rep {b} {uplevel 1 $b}
proc f {} {foreach i {1 2} {rep {set x [break]}; puts $i}}
puts [catch {f} m]:$m
### p_break_sub_return
proc rep {b} {uplevel 1 $b}
proc f {} {rep {set x [return 5]}; puts after; return 1}
puts [catch {f} m]:$m
### p_error
proc rep {b} {uplevel 1 $b}
proc f {} {rep {error zap; puts dead}; puts after; return 1}
puts [catch {f} m]:$m
### p_break_cond
proc rep {b} {uplevel 1 $b}
proc f {} {foreach i {1 2} {rep {if {[break]} {puts x}}; puts $i}}
puts [catch {f} m]:$m
### p_return_proc
proc rep {b} {uplevel 1 $b}
proc bye {} {return -code return 9}
proc f {} {rep {bye}; puts after; return 1}
puts [catch {f} m]:$m
### p_brk_proc
proc rep {b} {uplevel 1 $b}
proc bye {} {return -code break 9}
proc f {} {foreach i {1 2} {rep {bye}; puts $i}; puts after; return 1}
puts [catch {f} m]:$m
### p_ns
namespace eval a {proc h {} {return a}; proc rep {b} {uplevel 1 $b}}
namespace eval b {proc h {} {return b}; proc f {} {a::rep {puts [h]; puts [namespace current]}}}
b::f
### p_expand
proc rep {b} {uplevel 1 $b}
proc f {} {rep {*}{{set k 3}}; puts $k}
f
### p_default
proc rep {{b {}}} {uplevel 1 $b}
proc f {} {set k 1; rep; rep {set k 3}; puts $k}
f
### p_wrongargs
proc rep {b} {uplevel 1 $b}
proc f {} {set k 1; catch {rep {set k 3} {set k 4}} m; puts $k$m}
f
### p_store_dead
proc rep {b} {uplevel 1 $b}
proc f {} {set k 1; rep {set k 3}; return}
f; puts ok
### p_store_flow
proc rep {b} {uplevel 1 $b}
proc f {} {set k 1; rep {puts $k; set k 3; set u 9}; puts $k; return}
f; puts ok
### p_in_if
proc rep {b} {uplevel 1 $b}
proc f {c} {if {$c} {rep {set k 3; if {1} {puts t}}} else {rep {set k 4}}; puts $k; return}
f 1; f 0
### p_bs_open
proc rep {b} {uplevel 1 $b}
proc f {} {rep \
  {set k 3; if {1} {puts t}; set k 4; puts $k}
}
f
### p_infoframe
proc rep {b} {uplevel 1 $b}
proc f {} {rep {puts [info level]; puts [llength [info level 0]]}}
f
