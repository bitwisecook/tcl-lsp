### local_scalar_then_array
proc f {n} {if {$n > 0} {set a(1) x; return [f [expr {$n-1}]]}; set a 5; return $a}
puts [catch {f 2} m]:$m
### local_scalar_then_global
set x G
proc f {n} {if {$n > 0} {set x 1; return [f [expr {$n-1}]]}; global x; return $x}
puts [catch {f 2} m]:$m
### global_then_local
set x G
proc f {n} {if {$n == 0} {set x 5; return $x}; global x; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m,$x
### variable_then_local
namespace eval q {variable x G; proc f {n} {if {$n == 0} {set x 5; return $x}; variable x; f [expr {$n-1}]}}
puts [catch {q::f 2} m]:$m,$q::x
### param_unset_array
proc f {n k} {if {$k == 0} {return $n}; unset n; set n(1) z; return [f 7 [expr {$k-1}]]}
puts [catch {f 1 2} m]:$m
### cb_in_param
proc cb {} {upvar 1 z z; incr z; return $z}
proc f {cb n} {$cb; if {$n == 0} {return $z}; return [f $cb [expr {$n-1}]]}
puts [catch {f cb 3} m]:$m
### incr_unset
proc f {n} {incr c; if {$n == 0} {return $c}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]:$m
### append_unset
proc f {n} {append c x; if {$n == 0} {return $c}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### lappend_unset
proc f {n} {lappend c x; if {$n == 0} {return $c}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### dict_set_unset
proc f {n} {dict set c $n x; if {$n == 0} {return $c}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### regexp_unset
proc f {n} {regexp {(3)} $n c; if {$n == 0} {return [info exists c]}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### scan_unset
proc f {s n} {scan $s %d c; if {$n == 0} {return [info exists c]}; f x [expr {$n-1}]}
puts [catch {f 1 2} m]:$m
### catch_var
proc f {n} {if {$n > 0} {catch {error a} m; return [f [expr {$n-1}]]}; return [info exists m]}
puts [catch {f 2} m]:$m
### catch_opts
proc f {n} {if {$n > 0} {catch {error a} m o; return [f [expr {$n-1}]]}; return $o}
puts [catch {f 2} m]:$m
### redefine_inside
proc f {n} {if {$n == 0} {return old}; proc f {n} {return new$n}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### redefine_inside_other
proc g {} {proc f {n} {return new$n}}
proc f {n} {if {$n == 0} {return old}; g; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### rename_inside
proc h n {return h$n}
proc f {n} {if {$n == 0} {return old}; rename f {}; rename h f; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### eval_redefine
proc f {n} {if {$n == 0} {return old}; eval {proc f {n} {return new$n}}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### quoted_body
proc f {n} "if {\$n == 0} {return done}; return \[f \[expr {\$n-1}\]\]"
puts [catch {f 2} m]:$m
### quoted_body2
proc f {n acc} "if {\$n == 0} {return \$acc}
  f \[expr {\$n-1}\] \$acc\x41"
puts [catch {f 2 q} m]:$m
### bare_param
proc f n {if {$n == 0} {return done}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### name_space
proc {my f} {n} {if {$n == 0} {return done}; return [{my f} [expr {$n-1}]]}
puts [catch {{my f} 2} m]:$m
### name_dollar
proc {f$} {n} {if {$n == 0} {return done}; return [{f$} [expr {$n-1}]]}
puts [catch {{f$} 2} m]:$m
### default_params
proc f {n {acc {1 2}}} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [concat $acc $n]]}
puts [catch {f 2} m]:$m
### quoted_params
proc f "n {acc x}" {if {$n == 0} {return $acc}; return [f [expr {$n-1}] $acc$n]}
puts [catch {f 2} m]:$m
### trailing_comment
proc f {n} {if {$n == 0} {return done}; return [f [expr {$n-1}]] ;# end {
}
puts [catch {f 2} m]:$m
### arg_order
proc f {a b n} {if {$n == 0} {return "$a $b"}; f $b $a [expr {$n-1}]}
puts [catch {f 1 2 3} m]:$m
### arg_side
proc f {a n} {if {$n == 0} {return $a}; f [incr n -1]$a $n}
puts [catch {f x 3} m]:$m
### single_arg_uses_self
proc f {l} {if {[llength $l] < 2} {return $l}; f [lrange $l 1 end]}
puts [catch {f {1 2 3}} m]:$m
### param_name_odd
proc f {{a b} n} {if {$n == 0} {return ok}; f 1 [expr {$n-1}]}
puts [catch {f 1 2} m]:$m
### param_name_space
proc f {{{a b}} n} {if {$n == 0} {return ${a b}}; f 1 [expr {$n-1}]}
puts [catch {f 9 2} m]:$m
### local_set_read
proc f {n} {if {$n == 2} {set q 1}; if {$n == 0} {return [catch {set q}]}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### local_err_read
proc f {n} {if {$n == 2} {set q 1}; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### info_locals
proc f {n} {if {$n > 0} {set q 1; return [f [expr {$n-1}]]}; return [info locals]}
puts [catch {f 3} m]:$m
### array_exists
proc f {n} {if {$n > 0} {set q(1) 1; return [f [expr {$n-1}]]}; return [array exists q][array get q]}
puts [catch {f 3} m]:$m
### array_set
proc f {n} {array set q [list $n 1]; if {$n > 0} {return [f [expr {$n-1}]]}; return [array size q]}
puts [catch {f 3} m]:$m
### foreach_last
proc f {n} {if {$n == 0} {return [info exists i]}; foreach i {1 2} {}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### foreach_empty
proc f {n l} {foreach i $l {}; if {$n == 0} {return $i}; f [expr {$n-1}] {}}
puts [catch {f 3 a} m]:$m
### unset_local
proc f {n} {if {$n == 0} {unset q; return gone}; set q 1; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### upvar0
proc f {n} {if {$n == 0} {set y 3; return [info exists z]}; upvar 0 z y; set y 1; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### lassign_local
proc f {n} {if {$n == 0} {return [info exists a]}; lassign {1 2} a b; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### gets_local
proc f {n} {if {$n == 0} {return [info exists a]}; binary scan ab a1a1 a b; f [expr {$n-1}]}
puts [catch {f 3} m]:$m
### while_break
proc f {n} {while {1} {if {$n < 5} break; incr n -1}; if {$n == 0} {return z}; f [expr {$n-1}]}
puts [catch {f 9} m]:$m
### switch_rec
proc f {n a} {switch -- $n {0 {return $a} 1 - 2 {f 0 b$a} default {f [expr {$n-1}] c$a}}}
puts [catch {f 5 x} m]:$m
### ns_rec
namespace eval a::b {proc f {n} {if {$n == 0} {return [namespace current]}; f [expr {$n-1}]}}
puts [catch {a::b::f 5} m]:$m
### ns_fq
namespace eval a {}
proc a::f {n} {if {$n == 0} {return [namespace current]}; ::a::f [expr {$n-1}]}
puts [catch {a::f 5} m]:$m
### ns_shadow
proc a {n} {return G$n}
namespace eval a {proc a {n} {if {$n == 0} {return in}; ::a [expr {$n-1}]}}
puts [catch {a::a 5} m]:$m
### return_level
proc f {n} {if {$n == 0} {return -code error bad}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]:$m
### return_break
proc f {n} {if {$n == 0} {return -code break}; f [expr {$n-1}]}
foreach i {1 2} {puts $i; f 2; puts no}
### deep_error
proc f {n} {if {$n == 0} {error x}; f [expr {$n-1}]}
puts [catch {f 3} m]:$m:$::errorCode
