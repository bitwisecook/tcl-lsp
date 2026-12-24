### z_for_noincr
proc f {c} {
    for {set z 0} {$z < 2} {puts n} { puts $c; break }
    return
}
puts [f 3]
### z_for_cond_ret
proc f {l} {
    for {set i 0} {$i < 10} {incr i} { if {$l} {return a} else {return b} }
    return none
}
puts [f 1]
### z_for_nonconst
proc f {l} {
    for {set i 0} {$i < [llength $l]} {incr i} { puts [lindex $l 0]; break }
    return none
}
puts [f {1 2}]
### z_for_sep
proc f {c} {
    set z 0
    for {} {$z < 2} {incr z} { puts $c; break }
    return
}
puts [f 3]
### z_for_top
for {set z 0} {$z < 2} {incr z} { puts c; break }
puts x
### z_for_error
proc f {} {
    for {set z 0} {$z < 2} {incr z} { puts c; error stop }
    return
}
puts [catch f m]$m
### z_while_incr
proc f {} {
    set z 0
    while {$z < 2} { puts c; break; incr z }
    return
}
puts [catch f m]$m
### z_for_method
oo::class create C {method f {c} {for {set z 0} {$z < 2} {incr z} { puts $c; break }; return}}
[C new] f 3
### o125_raise
proc f {a c} {set b [expr {1/$a}]; if {$c} {puts $b}; return ok}
puts [catch {f 0 0} m]$m
### o125_unset
proc f {c} {set b [expr {$a+1}]; if {$c} {puts $b}; return ok}
puts [catch {f 0} m]$m
### o3368_nonrec
proc g {x} {return g$x}
proc f {p} {
    set p 1
    return [g [expr {$p-1}]]
}
puts [f 3]
### o3368_nonrec_named
proc g {x} {return g$x}
proc f {p} {
    puts $p
    set p 1
    return [g [expr {$p-1}]]
}
puts [f 3]
### retcode_only
proc f {n a} {
    if {$n < 0} {return -code error "bad n"}
    if {$n == 0} {return $a}
    return [f [expr {$n-1}] [expr {$a*2}]]
}
puts [f 3 1]
### ns_import_self
namespace eval m {namespace export f; proc f {n} {if {$n == 0} {return ok}; f [expr {$n-1}]}}
namespace import ::m::f
puts [f 3]
### O121_package
package require Tcl
proc f {n} {if {$n == 0} {puts ok} else {f [expr {$n-1}]}}
f 3
### O121_plain
proc f {n} {if {$n == 0} {puts ok} else {f [expr {$n-1}]}}
f 3
### O121_retcode
proc f {n} {if {$n < 0} {return -code error bad}; if {$n == 0} {puts ok} else {f [expr {$n-1}]}}
f 3
### quoted_params2
proc f "n acc" {if {$n == 0} {return $acc}; return [f [expr {$n-1}] $acc$n]}
puts [catch {f 2 x} m]:$m
### var_named_like_helper
proc list2 {v} {upvar 1 $v x; incr x}
proc f {n list2} {if {$n == 0} {return $list2}; return [f [expr {$n-1}] $list2]}
puts [f 2 x]
