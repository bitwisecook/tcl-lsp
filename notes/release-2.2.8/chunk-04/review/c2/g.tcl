### catch_result
proc f {} {catch {set x 5} r; puts $r; return}
f
### catch_result2
proc f {} {catch {puts a; set y 4; set x 5} r; puts $r; return}
f
### cs_if_result
proc f {} {set y [if {1} {set x 5}]; puts $y; return}
f
### cs_try
proc f {} {set y [try {set x 5} finally {set q 1}]; puts $y; return}
f
### cs_try_on
proc f {} {puts [try {set x 5} on ok {r} {set z $r; set k 3}]; return}
f
### try_return
proc f {} {return [try {set x 5} finally {}]}
puts [f]
### try_fallthrough
proc f {} {try {set x 5} on ok {r} - on error {e} {puts "h [info exists e]"}; return}
puts [catch f m]:$m
### try_fallthrough2
proc f {} {try {set x 5} on error {e} - on ok {r} {puts "$r"}; return}
puts [catch f m]:$m
### try_opts
proc f {} {try {set x 5} on ok {r o} {puts "$r $o"}; return}
f
### try_opts_only
proc f {} {try {set x 5} on ok {{} o} {puts "$o"}; return}
f
### try_nested_result
proc f {c} {try {if {$c} {set x 5} else {set y 6}} on ok {r} {puts $r}; return}
f 1; f 0
### try_nested_switch
proc f {c} {try {switch $c {1 {set x 5} default {set y 6}}} on ok {r} {puts $r}; return}
f 1; f 0
### try_in_try
proc f {} {try {try {set x 5} finally {set y 1}} on ok {r} {puts $r}; return}
f
### try_handler_result_outer
proc f {} {try {try {error q} on error {} {set x 7}} on ok {r} {puts $r}; return}
f
### try_in_catch
proc f {} {catch {try {set x 5} on ok {r} {puts $r; set v 4}} z; puts $z; return}
f
### try_in_foreach
proc f {} {foreach i {1 2} {try {set x $i} on ok r {puts $r}}; return}
f
### try_varname_brace
proc f {} {try {set x 1} on ok r {puts $r}; return}
f
### try_empty_name
proc f {} {try {set x 1} on ok {} {puts ok}; return}
f
### try_dynamic_vars
proc f {} {set v {r o}; try {set x 1} on ok $v {puts $r}; return}
f
### try_bs_vars
proc f {} {try {set x 1} on ok \x72 {puts $r}; return}
f
### try_method
oo::class create C {method m {} {try {set x 5} on ok {r} {puts $r}; return}}
[C new] m
### try_lambda
apply {{} {try {set x 5} on ok {r} {puts $r}; return}}
### try_ns
namespace eval q {try {set x 5} on ok {r} {puts $r}; proc g {} {try {set x 5} on ok {r} {puts $r}; return}}
q::g
### try_top
try {set x 5; set y 6} on ok {r} {puts $r}
puts end
### try_const_prop
proc f {} {try {set x 5} on ok {r} {puts $r$x}; return}
f
### try_overwrite
proc f {} {set x 1; try {set x 5} on ok {r} {puts $r}; set x 4; puts $x; return}
f
### try_o112_last
proc f {} {try {set y 3; puts a; if {0} {set z 1}} on ok {r} {puts <$r>}; return}
f
### try_o112_while
proc f {} {try {set y 3; expr {1+2}; while {0} {set z 1}} on ok {r} {puts <$r>}; return}
f
### try_ret_handler
proc f {} {try {return 5} on return {r} {puts <$r>}; return}
f
### try_incr
proc f {} {set i 1; try {incr i} on ok {r} {puts <$r>}; return}
f
### dictfor_result
proc f {} {set z [dict for {k v} {a 1} {set q $v}]; puts <$z>; return}
f
### dictmap
proc f {} {puts [dict map {k v} {a 1 b 2} {set q $k$v}]; return}
f
### lmap
proc f {} {puts [lmap v {1 2} {set q a$v}]; return}
f
### lmap_stmt
proc f {} {lmap v {1 2} {puts $v; if {0} {}}}
puts <[f]>
### time_res
proc f {} {eval {set x 4}}
puts [f]
### nseval_res
puts [namespace eval q {set x 4}]
### uplevel_res
proc f {} {uplevel 1 {set x 4}}
puts [f]
### catch_bare
proc f {} {return 1; catch return}
puts [f]
### dead_dictfor_bare
proc f {} {dict for {k v} {a 1} return; puts x; return 3}
puts [f]
### dead_dictfor
proc f {} {dict for {k v} {a 1 b 2} {puts $k; continue; puts x}; return 3}
puts [f]
### dead_switch_bare_list
proc f {x} {switch 1 {1 {puts a} 2 break default return}; return b}
puts [f 1]
### dead_switch_bare_words
proc f {x} {switch 1 1 {puts a} 2 break default return; return b}
puts [f 1]
### dead_switch_after_return
proc f {x} {switch $x 1 {return 4; puts a} 2 {return; break} default return; puts z}
puts [f 1][f 2]
### dead_for_bare
proc f {} {for {set i 0} {0} continue break; return b}
puts [f]
### dead_for_bare2
proc f {} {for {set i 0} {$i<2} {incr i} {break; puts a}; puts $i; return b}
puts [f]
### dead_for_next
proc f {} {for {set i 0} {1} {incr i} {break}; puts $i; return b}
puts [f]
### dead_for_next_bare
proc f {} {for {set i 0} 1 {continue} {break}; puts $i; return b}
puts [f]
### dead_for_next_bare2
proc f {} {for {set i 0} 1 continue break; puts $i; return b}
puts [f]
### dead_while_bare
proc f {} {while 0 break; return b}
puts [f]
### dead_while_bare2
proc f {} {while 1 return; puts x; return b}
puts [f]
### dead_elseif_cond
proc f {} {if {1} {puts a} elseif {[string length abc]} {puts b} else return; return z}
puts [f]
### dead_elseif_cond2
proc f {x} {if {$x} {puts a; return 1; if {[f 0]} break elseif {[g]} return}; return z}
puts [f 1]
### dead_quoted_body
proc f {x} {if {0} "puts a" else "puts b"; if $x "return 1; puts no"; return z}
puts [f 1]
### dead_try_bare
proc f {} {try return on error {} break finally {puts f}; puts x}
puts [f]
### dead_try_handler
proc f {} {try {set a 1; puts $a} on error e return on ok {} {puts ok}; puts x}
puts [f]
### dead_bs_body
proc f {} {return 1; if 1 \
   break}
puts [f]
### dead_bs_body2
proc f {} {foreach i {1 2} {continue; if 1 \
   break
   puts x}; return 7}
puts [f]
### dead_comment
proc f {} {return 1 ;# }{
}
puts [f]
### dead_semis
proc f {} {return 1;;; puts a;;; puts b; # c
}
puts [f]
### dead_after_error
proc f {} {error x; puts a}
puts [catch f m]$m
### dead_exit
puts a; exit; puts b
### dead_exit_proc
proc f {} {puts a; exit 3; puts b}
f
puts c
### dead_brk_sub
proc f {} {foreach i {1 2} {puts $i; set x [continue]; puts dead}; return r}
puts [f]
### dead_ret_sub
proc f {} {set x [return 5]; puts dead}
puts [f]
### dead_infinite
proc f {} {while 1 {if {[incr i] > 3} {return $i}}; puts dead}
puts [f]
### o112_trailing_bs
proc f {} {if {1} {puts a\ }; return}
f
### o112_trailing_bs2
proc f {} {if {1} {puts a\\ }; return}
f
### o112_trailing_bs3
proc f {} {if {1} {puts a\ 
}; return}
f
### o112_trailing_bs4
proc f {} {if {1} {puts a\	}
return}
f
### o112_trailing_bs_nl
proc f {} {if {1} {puts a \
}
return}
f
### o112_trailing_bs_cr
proc f {} {if {1} {puts a\  
  }
return}
f
### o112_comment_tail
proc f {} {if {1} {puts a ;# c}; puts b; return}
f
### o112_comment_bs
proc f {} {if {1} {puts a ;# c \
 more
}; puts b; return}
f
### o112_multi
proc f {} {
    if {1} {
        puts "x
  y"
        set l {
   a
 }
        puts $l
    }
    return
}
f
### o112_sw_ft
proc f {} {switch b {a - b - c {puts c} default {puts d}}; return}
f
### o112_sw_bs
proc f {} {switch b a {puts a} b {puts b\ }; return}
f
### o112_sw_bare
proc f {} {foreach i {1 2} {switch b a continue b break; puts z}; return}
f
### o112_if_bare
proc f {} {foreach i {1 2} {if 1 break; puts z}; return}
f
### o112_if_bare2
proc f {} {if 1 return else puts; puts z; return}
f
### o112_if_dec
proc f {} {if 1 puts\ hi; if 1 "puts \"a b\""; if 1 "puts a\n puts b"; return}
f
### o112_then
proc f {} {if 1 then {puts a} else {puts b}; if 0 then {puts a} {puts b}; return}
f
