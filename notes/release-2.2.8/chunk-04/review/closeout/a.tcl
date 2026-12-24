### ifread
proc f {p} {if {$p} {puts [catch {set b} m]:$m} else {puts no}; set b 5; puts x$b}
f 1; f 0
### loopread
proc f {} {for {set i 0} {$i<2} {incr i} {if {$i} {puts $b}; set b 5}; puts end}
puts [catch f m]:$m
### loopread2
proc f {} {foreach i {1 2} {puts [catch {puts $b} m]:$m; set b 5}}
f
### loopread3
proc f {} {foreach i {1 2} {if {$i==1} {puts [info exists b]} else {puts $b}; set b 5}}
f
### whileunset
proc f {} {set b 5; set n 0; while {$n<2} {incr n; puts [catch {puts $b} m]:$m; unset -nocomplain b}}
f
### unsetread
proc f {} {set b 5; puts $b; unset b; puts [catch {puts $b} m]:$m}
f
### unsetread2
proc f {p} {set b 5; if {$p} {unset b}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### unsetreset
proc f {p} {set b 5; if {$p} {unset b}; if {$p} {return $b}; set b 5; puts $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### catchset
proc f {p} {catch {if {$p} {error x}; set b 5}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### catchset2
proc f {p} {catch {incr p; set b 5} e; puts $e; puts $b}
puts [catch {f x} m]:$m; puts [catch {f 0} m]:$m
### exprread
proc f {p} {if {$p} {return [expr {$b+1}]}; set b 5; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### condread
proc f {p} {if {$p && $b == 5} {return yes}; set b 5; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### whilecond
proc f {} {while {$b < 5} {set b 5}; return $b}
puts [catch {f} m]:$m
### dowhile
proc f {} {while 1 {if {[info exists b] && $b==5} break; set b 5}; return $b}
puts [catch {f} m]:$m
### strinterp
proc f {p} {if {$p} {return "a $b c"}; set b 5; return "a $b c"}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cmdsub
proc f {p} {if {$p} {return [string length $b]}; set b 5; return [string length $b]}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### setb
proc f {p} {if {$p} {return [set b]}; set b 5; return [set b]}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### appendb
proc f {p} {if {$p} {append b x; return $b}; set b 5; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### incrb
proc f {p} {if {$p} {incr b; return $b}; set b 1; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### incrsame
proc f {p} {if {$p} {puts [catch {incr b} m]:$m}; set b 5; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### lappendb
proc f {p} {if {$p} {lappend b 5; return $b}; set b 5; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### lindexb
proc f {p} {if {$p} {return [lindex $b 0]}; set b {5 6}; return [lindex $b 0]}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### switchb
proc f {p} {switch $p {1 {return $b} 0 {set b 5}}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m; puts [catch {f 2} m]:$m
### switchsubj
proc f {p} {if {$p} {switch $b {5 {return five}}}; set b 5; switch $b {5 {return cinq}}}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### foreachlist
proc f {p} {if {$p} {foreach x $b {puts $x}}; set b {5 6}; foreach x $b {puts $x}}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### toplevel
puts [catch {puts $b} m]:$m
set b 5
puts $b
### toplevelif
if {[llength $argv] == 0} {puts [catch {set q $b} m]:$m}
set b 5
puts $b
### cmdsubassign
proc f {p} {if {$p <= 0} {return $b}; set b [string length abcde]; puts x$b}
puts [catch {f 0} m]:$m; f 1
### cmdsubassign2
proc f {p} {if {$p <= 0} {return $b}; set b 5; set c [string length abcde]; puts x$b$c}
puts [catch {f 0} m]:$m; f 1
### cmdsubassign3
proc f {p} {if {$p <= 0} {return $b}; set c [string length abcde]; set b [expr {$c+1}]; return $b$c}
puts [catch {f 0} m]:$m; puts [f 1]
### cmdsubassign4
proc f {p} {if {$p <= 0} {puts $b}; set c [clock seconds]; set b 5; return $b}
puts [catch {f 0} m]:$m; puts [f 1]
### incrabs
proc f {p} {if {$p} {return $b}; set b 0; incr b 0; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### nestedproc
namespace eval n {proc f {p} {if {$p} {return $b}; set b 5; return $b}}
puts [catch {n::f 1} m]:$m; puts [catch {n::f 0} m]:$m
### nsvar
namespace eval n {variable b; proc f {p} {variable b; if {$p} {return $b}; set b 5; return $b}}
puts [catch {n::f 1} m]:$m; puts [catch {n::f 0} m]:$m
### nsbody
namespace eval n {puts [catch {puts $b} m]:$m; set b 5; puts $b}
### globalb
proc f {p} {global b; if {$p} {return $b}; set b 5; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m;puts [catch {f 1} m]:$m;
### returnunused
proc f {p} {if {$p} {set c $b}; set b 5; puts $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### returnval
proc f {p} {if {$p} {set c $b; puts $c; return}; set b 5; set c $b; puts $c}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### caller
proc f {p} {if {$p} {return [g $b]}; set b 5; return [g $b]}
proc g {x} {return <$x>}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### arrayelt
proc f {p} {if {$p} {return $a(x)}; set a(x) 5; return $a(x)}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### indexvar
proc f {p} {set a(5) q; if {$p} {return $a($b)}; set b 5; return $a($b)}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### infoex
proc f {p} {if {$p} {set r [info exists b]} else {set b 5; set r [info exists b]$b}; return $r}
puts [f 1][f 0]
### infoex2
proc f {} {foreach i {1 2} {if {[info exists b]} {puts $b} else {puts none}; set b 5}}
f
### elseifc
proc f {p} {if {$p == 3} {set b 5} elseif {$b == 5} {puts 5}; set b 5; puts $b}
puts [catch {f 1} m]:$m; puts [catch {f 3} m]:$m
### ternary
proc f {p} {puts [expr {$p ? $b : 1}]; set b 5; puts $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### forstep
proc f {} {for {set i 0} {$i<2} {incr i $b} {puts $i}; set b 5}
puts [catch f m]:$m
### forstep2
proc f {} {for {set i 0} {$i<9} {incr i $b} {puts $i; if {$i == 0} {continue}; set b 5}}
puts [catch f m]:$m
### breakb
proc f {p} {foreach i {1 2} {if {$p} break; set b 5}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### twovar
proc f {p} {if {$p} {set a $b}; set b 5; set a $b; return $a}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### ifcondfold
proc f {p} {if {$p} {if {$b} {puts t} else {puts e}}; set b 1; if {$b} {puts T}}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### whilefold
proc f {p} {if {$p} {while {$b} {puts t; break}}; set b 1; while {$b} {puts T; break}}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### evalb
proc f {p} {if {$p} {eval {puts $b}}; set b 1; eval {puts $b}}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### upl
proc f {p} {if {$p} {uplevel 0 {puts $b}}; set b 1; uplevel 0 {puts $b}}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cmdname
proc f {p} {if {$p} {$b hi}; set b puts; $b hi}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### subst
proc f {p} {if {$p} {return [subst {$b}]}; set b 1; return [subst {$b}]}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
