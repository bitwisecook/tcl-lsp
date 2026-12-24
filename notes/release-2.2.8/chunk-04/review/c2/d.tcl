### none

proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### uplevel_dyn
proc rep {b} {uplevel 1 $b}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### uplevel_nolevel
proc rep {b} {uplevel $b}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### eval_dyn
set s {set q 1}; eval $s
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### eval_expand
set s {set q 1}; {*}$s
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### if_dyn
set c 1; set b {}; if $c $b
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### package
package require Tcl
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### source
catch {source nofile.tcl}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### nsimport_other
namespace eval m {namespace export g; proc g {} {}}; namespace import m::g
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### ns_import_star
namespace eval m {namespace export g; proc g {} {}}; namespace import m::*
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### cmd_var
set c list; $c a
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### upvar_helper
proc h {v} {upvar 1 $v x; incr x}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### upvar_named_n
proc n {v} {upvar 1 $v x; incr x}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### alias
interp alias {} g {} list
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### rename_other
proc zz {} {}; rename zz yy
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### rename_dyn
proc zz {} {}; set o zz; rename $o yy
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### foreach_proc
foreach x {a b} {proc $x {} {}}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### trace
proc w args {}; trace add variable z write w
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### after
after 100000 {set x 1}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### oo
oo::class create C {method m {} {return 1}}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### proc_dup
proc f {n acc} {return 1}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### cond_proc
if {[info commands zork] eq ""} {proc zork {} {}}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### catch_proc
catch {proc zork {} {}}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### ret_code
proc h {} {return -code error x}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### unknown
proc unknown args {}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### nseval_dyn
set b {}; namespace eval q $b
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### apply
apply {{x} {set x}} 1
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### subst
set t x; subst $t
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### interp
interp create i; i eval {set x 1}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### lsort_cmd
proc cm {a b} {string compare $a $b}; lsort -command cm {a b}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### apply_var
set l {x {set x}}; apply $l 1
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### coroutine
proc co {} {yield}; coroutine cc co
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### dict_with
set d {a 1}; dict with d {}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### catch_var_script
set s {}; catch $s
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### expr_unbraced
set a 1; expr $a+1
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### while_unb
set a 0; set b {}; while $a $b
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### default_unused
proc g {x} {return "f returns $x"}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### after_var
set s {}; after 100000 $s
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
### tk_bind
proc bind args {}; bind . <a> {f 1 2}
proc f {n acc} {if {$n == 0} {return $acc}; return [f [expr {$n-1}] [expr {$acc*$n}]]}
puts [f 3 1]
