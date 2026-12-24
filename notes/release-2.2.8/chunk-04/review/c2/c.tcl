### fact
proc fact {n {acc 1}} {
    if {$n <= 1} { return $acc }
    return [fact [expr {$n - 1}] [expr {$acc * $n}]]
}
puts [fact 10]
### gcd
proc gcd {a b} {
    if {$b == 0} {
        return $a
    }
    gcd $b [expr {$a % $b}]
}
puts [gcd 48 36]
### walk
proc walk {l {out {}}} {
    if {![llength $l]} { return $out }
    set head [lindex $l 0]
    lappend out [string toupper $head]
    return [walk [lrange $l 1 end] $out]
}
puts [walk {a b c}]
### find
proc find {l x i} {
    if {$i >= [llength $l]} { return -1 }
    if {[lindex $l $i] eq $x} { return $i }
    find $l $x [expr {$i+1}]
}
puts [find {a b c} c 0]
### validated
proc fact {n acc} {
    if {$n < 0} { return -code error "negative" }
    if {$n == 0} { return $acc }
    return [fact [expr {$n-1}] [expr {$acc*$n}]]
}
puts [fact 5 1]
### errcall
proc fact {n acc} {
    if {$n < 0} { error "negative" }
    if {$n == 0} { return $acc }
    return [fact [expr {$n-1}] [expr {$acc*$n}]]
}
puts [fact 5 1]
### else_form
proc cd {n} {
    if {$n > 0} {
        puts $n
        cd [expr {$n-1}]
    } else {
        puts liftoff
    }
}
cd 3
### implicit_end
proc cd {n} {
    if {$n > 0} {
        puts $n
        cd [expr {$n-1}]
    }
}
cd 3
### foreach_in
proc sum {l tot} {
    if {$l eq ""} {return $tot}
    foreach x $l {break}
    sum [lrange $l 1 end] [expr {$tot+$x}]
}
puts [sum {1 2 3} 0]
### lassign_in
proc sum {l tot} {
    if {$l eq ""} {return $tot}
    set l [lassign $l x]
    sum $l [expr {$tot+$x}]
}
puts [sum {1 2 3} 0]
### helper
proc dec {n} {expr {$n-1}}
proc f {n} {if {$n == 0} {return ok}; f [dec $n]}
puts [f 3]
### other_uplevel
proc repeat {n body} {while {[incr n -1] >= 0} {uplevel 1 $body}}
proc f {n} {if {$n == 0} {return ok}; f [expr {$n-1}]}
repeat 2 {puts [f 3]}
### global_counter
set calls 0
proc f {n} {global calls; incr calls; if {$n == 0} {return ok}; f [expr {$n-1}]}
puts [f 3]$calls
### regexp_guard
proc strip {s} {
    if {[regexp {^\((.*)\)$} $s -> inner]} { return [strip $inner] }
    return $s
}
puts [strip ((a))]
### regexp_guard_tail
proc strip {s} {
    if {![regexp {^\((.*)\)$} $s -> inner]} { return $s }
    strip $inner
}
puts [strip ((a))]
### catch_inside
proc f {n} {if {[catch {expr {$n-1}} m]} {return bad}; if {$m < 0} {return ok}; f $m}
puts [f 3]
### info_exists_arr
proc f {n} {global env; if {[info exists env(ZZ$n)]} {return hit}; if {$n == 0} {return none}; f [expr {$n-1}]}
puts [f 3]
### dyn_proc_elsewhere
foreach nm {a b} {proc $nm {} [list return $nm]}
proc f {n} {if {$n == 0} {return ok}; f [expr {$n-1}]}
puts [f 3][a]
### rename_puts
rename puts _puts
proc puts {x} {_puts $x}
proc f {n} {if {$n == 0} {return ok}; f [expr {$n-1}]}
puts [f 3]
### trace_elsewhere
proc w {a b c} {}
trace add variable z write w
proc f {n} {if {$n == 0} {return ok}; f [expr {$n-1}]}
set z 1; puts [f 3]
### ns_import
namespace eval m {namespace export f; proc f {n} {if {$n == 0} {return ok}; f [expr {$n-1}]}}
namespace import m::f
puts [f 3]
### dead_after_return
proc f {} {return 1; puts dead; set x 2}
puts [f]
### dead_if0
proc f {} {if {0} {puts dead}; puts live; return}
f
### dead_else
proc f {} {if {1} {puts live} else {puts dead}; return}
f
### dead_bare
proc f {} {foreach i {1 2} {if {$i == 1} continue; puts $i; break; puts dead}; return}
f
### store_near_try
proc f {} {set u 1; set r 2; try {set z 9; set r 3; error x} on error {m} {set k 8; puts $r}; return}
f
### store_near_try2
proc f {} {set u 1; try {puts hi} finally {set q 2; puts bye}; return}
f
### store_try_novar
proc f {} {try {set z 9} on ok {} {puts ok}; return}
f
### store_try_var
proc f {} {try {set y 2; set z 9} on ok {r} {puts $r}; return}
f
### store_const
proc f {} {set a 1; set b $a; puts $b; return}
f
### dead_cond_cmd
proc f {} {return 1; if {[string length abc]} {puts x} else {puts y}}
puts [f]
### dead_while_cmd
proc f {} {return 1; while {[string length abc] > 2} {puts x}; puts z}
puts [f]
### dead_in_uplevel_proc
proc u {} {uplevel 1 {set q 5; puts $q}}
proc f {} {u; return}
f
