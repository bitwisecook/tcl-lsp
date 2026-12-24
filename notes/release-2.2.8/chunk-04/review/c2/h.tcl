### bsnl_brace
proc f {} {if {1} {puts a \
}}
f
### bsnl_semi
proc f {} {if {1} {puts a \
}; puts b}
f
### bsnl_else
proc f {} {if {0} {} else {
   puts a \
}
puts b}
f
### bsnl_switch
proc f {} {switch a {a {puts a \
}}
puts b}
f
### bsnl_for
proc f {} {for {set i 1 \
} {0} {} {}
puts b$i}
f
### bsnl_blank
proc f {} {if {1} {puts a \

}
puts b}
f
### bsnl_comment
proc f {} {if {1} {puts a ;# x \
}
puts b}
f
### tc_catch
proc f {n} {if {$n == 0} {error q}; if {$n > 5} {return big} else {f [expr {$n-1}]}}
puts [catch {f 2} m]:$m
### tc_ns_local_cmd
namespace eval a {proc f {n} {if {$n <= 0} {puts done} else {puts $n; f [expr {$n-1}]}}}
a::f 2
### tc_expand
proc f {args} {if {[llength $args] == 0} {puts done} else {puts $args; f {*}[lrange $args 1 end]}}
f 1 2 3
### tc_wrongargs
proc f {a b} {if {$a} {puts t} else {f 1}}
puts [catch {f 0 0} m]:$m
### tc_wrongargs2
proc f {a b} {if {$a} {return t}; return [f 1]}
puts [catch {f 0 0} m]:$m
### tc_finally
proc f {n} {try {if {$n == 0} {return z}; return [f [expr {$n-1}]]} finally {puts fin$n}}
puts [f 2]
### tc_cond_catch
proc f {n} {catch {return [f [expr {$n-1}]]}; return q}
puts ok
### tc_trace_leave
proc w args {puts leave}
proc f {n} {if {$n == 0} {puts z} else {f [expr {$n-1}]}}
trace add execution f leave w
f 2
### tc_trace_enter_loop
proc w args {puts enter}
proc f {n} {if {$n == 0} {return z}; return [f [expr {$n-1}]]}
trace add execution f enter w
f 2
### tc_trace_unset_local
proc w args {puts unset}
proc f {n} {set v 1; trace add variable v unset w; if {$n == 0} {return z}; puts n$n; return [f [expr {$n-1}]]}
f 2
### tc_trace_local_end
proc w args {puts unset}
proc f {n} {if {$n == 0} {return z}; trace variable n u w; f [expr {$n-1}]}
f 2
### tc_infolevel_callee
proc lv {} {return [info level]}
proc f {n} {if {$n == 0} {return [lv]}; f [expr {$n-1}]}
puts [f 3]
### tc_infolevel_expr
proc f {n} {if {$n == 0} {return [expr {[info level]+1}]}; f [expr {$n-1}]}
puts [f 3]
### tc_infolevel_alias
interp alias {} lv {} info level
proc f {n} {if {$n == 0} {return [lv]}; f [expr {$n-1}]}
puts [f 3]
### tc_infolevel_ens
proc f {n} {if {$n == 0} {return [::tcl::info::level]}; f [expr {$n-1}]}
puts [f 3]
### tc_level_abbrev
proc f {n} {if {$n == 0} {return [info lev]}; f [expr {$n-1}]}
puts [f 3]
### tc_level_method
oo::class create C {method lv {} {return [info level]}}
C create c
proc f {n} {if {$n == 0} {return [c lv]}; f [expr {$n-1}]}
puts [f 3]
### tc_level_method_upvar
oo::class create C {method lv {} {upvar 1 q q; incr q; return $q}}
C create c
proc f {n} {c lv; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_level_lambda
set l {{} {upvar 1 q q; incr q; return $q}}
proc f {n} {apply $::l; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_after_level
proc f {n} {if {$n == 0} {return $::r}; set ::r [lsort -command {apply {{a b} {return [info level]}}} {1 2}]; f [expr {$n-1}]}
puts [f 3]
### tc_ns_ensemble
namespace eval e {namespace export *; namespace ensemble create; proc up {} {upvar 1 q q; incr q}}
proc f {n} {e up; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_ns_ensemble_map
proc hid {} {upvar 1 q q; incr q}
namespace ensemble create -command e -map {up hid}
proc f {n} {e up; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_alias_proc
proc hid {} {upvar 1 q q; incr q}
interp alias {} e {} hid
proc f {n} {e; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_rename_proc
proc hid {} {upvar 1 q q; incr q}
rename hid e
proc f {n} {e; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_ns_path
namespace eval o {proc hid {} {upvar 1 q q; incr q}}
namespace path o
proc f {n} {hid; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_const_cmd
proc hid {} {upvar 1 q q; incr q}
set ::c hid
proc f {n} {$::c; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_const_cmd_expr
proc hid {} {upvar 1 q q; incr q}
set ::c hid
proc f {n} {if {[$::c] > 9} {return x}; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_const_cmd_str
proc hid {} {upvar 1 q q; incr q}
proc f {n} {hi[set d d]; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_const_cmd_brace
proc hid {} {upvar 1 q q; incr q}
proc f {n} {hi\x64; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_expand_cmd
proc hid {} {upvar 1 q q; incr q}
set c hid
proc f {n} {{*}$::c; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_unknown
proc unknown {args} {upvar 1 q q; incr q}
proc f {n} {zork; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_varname_trace
proc w {n a o} {upvar 1 q q; incr q}
trace add variable g read w
set g 1
proc f {n} {set ::g; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_exec_trace
proc w {args} {upvar 1 q q; incr q}
proc h {} {}
trace add execution h enter w
proc f {n} {h; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_mathfunc
proc tcl::mathfunc::hid {} {upvar 1 q q; incr q}
proc f {n} {if {hid() > 9} {return x}; if {$n == 0} {return $q}; f [expr {$n-1}]}
puts [f 3]
### tc_mathfunc_level
proc tcl::mathfunc::lv {} {info level}
proc f {n} {if {$n == 0} {return [expr {lv()}]}; f [expr {$n-1}]}
puts [f 3]
### tc_dict_upd
proc f {d n} {if {$n > 0} {dict with d {}; return [f $d [expr {$n-1}]]}; return [info exists k]}
puts [f {k 1} 2]
### tc_dict_upd2
proc f {d n} {dict with d {}; if {$n == 0} {return $k}; f {} [expr {$n-1}]}
puts [catch {f {k 1} 2} m]:$m
### tc_dict_update
proc f {d n} {dict update d k v {}; if {$n == 0} {return [info exists v]}; f {} [expr {$n-1}]}
puts [catch {f {k 1} 2} m]:$m
### tc_dict_for
proc f {d n} {dict for {k v} $d {}; if {$n == 0} {return $k}; f {} [expr {$n-1}]}
puts [catch {f {k 1} 2} m]:$m
### tc_lassign_param
proc f {l n} {if {$n == 0} {return $l}; set l [lassign $l a]; f [concat $l $a] [expr {$n-1}]}
puts [f {1 2 3} 2]
### tc_expr_read
proc f {n} {if {$n < 2 && [info exists z]} {return z}; if {$n == 0} {return no}; set z 1; f [expr {$n-1}]}
puts [f 3]
### tc_var_in_str
proc f {n} {if {$n == 0} {return [catch {expr {$z}}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
### tc_vwait
proc f {n} {if {$n == 0} {return ok}; after 1 {set ::zz 1}; vwait ::zz; f [expr {$n-1}]}
puts [f 3]
### tc_break_arg
proc f {n} {if {$n == 0} {return ok}; f [break]}
puts [catch {f 3} m]:$m
### tc_nested_loop_ret
proc f {n} {foreach i {1 2 3} {if {$n == $i} {return i$i}}; f [expr {$n-1}]}
puts [f 7]
### tc_comment_body
proc f {n} {
    # f {
    if {$n == 0} {return ok} ;# }
    f [expr {$n-1}]
}
puts [f 7]
### tc_proc_dup_text
proc n {n} {n}
proc f {f} {if {$f == 0} {return ok}; f [incr f -1]}
puts [f 7]
### tc_body_in_params
proc f {{n 0} {b 1}} {if {$n == 0} {return ok$b}; f [incr n -1] $b}
puts [f 7]
### tc_multi_line_call
proc f {n acc} {
    if {$n == 0} {return $acc}
    f [expr {$n-1}] \
      "$acc
  x"
}
puts [f 2 q]
### tc_multi_line_call2
proc f {n acc} {
    if {$n == 0} {return $acc}
    return [f [expr {$n-1}] \
      [string range $acc 0 \
         end]\ y]
}
puts [f 2 q]
### tc_hash_arg
proc f {n acc} {if {$n == 0} {return $acc}; f [expr {$n-1}] #$acc}
puts [f 2 q]
### tc_hash_single
proc f {n} {if {[string length $n] > 3} {return $n}; f #$n}
puts [f q]
### tc_brace_arg
proc f {n acc} {if {$n == 0} {return $acc}; f [expr {$n-1}] {$acc [x]}}
puts [f 2 q]
### tc_empty_arg
proc f {n acc} {if {$n == 0} {return <$acc>}; f [expr {$n-1}] ""}
puts [f 2 q]
### tc_seq_param
proc f {n n2} {if {$n == 0} {return $n2}; f [incr n -1] $n}
puts [f 3 q]
### tc_param_link
proc f {n} {upvar #0 g($n) g; if {$n == 0} {return [array size ::g]}; set g $n; f [expr {$n-1}]}
puts [f 3]
### tc_uplevel_call
proc f {n} {if {$n == 0} {return ok}; f [expr {$n-1}]}
proc g {} {uplevel 1 f 2}
puts [g]
### tc_as_name_kw
proc f {n} {if {$n == 0} {return ok}; ::f [expr {$n-1}]}
puts [f 2]
### tc_yield
proc f {n} {if {$n == 0} {return ok}; yield $n; f [expr {$n-1}]}
puts [coroutine c f 2][c][c]
### tc_unset_param
proc f {n} {if {$n == 0} {return ok}; set m [expr {$n-1}]; unset n; f $m}
puts [f 2]
### tc_const_param
proc f {n} {if {$n == 0} {return ok}; f 0}
puts [f 2]
### tc_elseif
proc f {n} {if {$n == 0} {return ok} elseif {$n == 3} {return [f 1]} else {return [f [expr {$n-1}]]}}
puts [f 5]
### tc_if1
proc f {n} {if 1 {if {$n == 0} {return ok}}; if {1} {f [expr {$n-1}]} else {return z}}
puts [f 5]
