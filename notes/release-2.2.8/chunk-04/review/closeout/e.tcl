### oo1
oo::class create A {method f {p} {if {$p} {return $b}; set b 5; return $b}}
set a [A new]; puts [catch {$a f 1} m]:$m; puts [catch {$a f 0} m]:$m
### oo2
oo::class create A {method f {p} {if {$p} {return $b}; set b [self class]; return $b}}
set a [A new]; puts [catch {$a f 1} m]:$m; puts [catch {$a f 0} m]:$m
### oo3
oo::class create A {method f {p} {if {$p} {puts [namespace tail $b]}; set b [self class]; puts [namespace tail $b]}}
set a [A new]; puts [catch {$a f 1} m]:$m; puts [catch {$a f 0} m]:$m
### oo4
oo::class create A {method f {p} {if {$p} {puts $b}; set b [self class]; set c [namespace tail $b]; puts $c$b}}
set a [A new]; puts [catch {$a f 1} m]:$m; puts [catch {$a f 0} m]:$m
### cs5
proc f {p} {if {$p} {puts [string length $b]}; set b [string repeat a 3]; puts [string length $b]}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cs6
proc f {} {foreach i {1 2} {if {$i == 1} {puts [catch {puts $b}]} else {puts $b}; set b [string length abc]}}
f
### cs7
proc f {p} {if {$p} {return "v=$b"}; set b [string length abc]; return "v=$b"}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cs8
proc f {p} {set r [string length abc]; if {$p} {return $b}; set b 5; return $b$r}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cs9
proc f {p} {catch {if {$p} {error x}; set b [string length abc]}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cs10
proc f {p} {if {$p} {set b [string length abc]}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cs11
proc f {p} {set b [string length abc]; if {$p} {unset b}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cs12
proc f {p} {if {$p} {if {$b == 3} {puts three} else {puts other}}; set b [string length abc]; puts $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cs13
if {[info exists argv0]} {puts [catch {set q "<$b>"} m]:$m}
set b [string length abc]
puts $b
### ns2
namespace eval n {proc f {p} {if {$p} {return $b}; set b [llength {a b}]; return $b}}
puts [catch {n::f 1} m]:$m; puts [catch {n::f 0} m]:$m
### lam
puts [catch {apply {p {if {$p} {return $b}; set b 5; return $b}} 1} m]:$m
puts [apply {p {if {$p} {return $b}; set b 5; return $b}} 0]
### lam2
puts [catch {apply {p {if {$p} {return $b}; set b [string length abc]; return $b}} 1} m]:$m
puts [apply {p {if {$p} {return $b}; set b [string length abc]; return $b}} 0]
### deadedge
proc f {p} {set z 0; if {$z} {return $b}; set b 5; if {$p} {return $b}; return x$b}
puts [f 1][f 0]
### tryr
proc f {p} {try {if {$p} {error e}; set b 5} on error {} {return $b}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### trys
proc f {p} {try {if {$p} {error e}; set b 5} finally {puts [catch {puts $b}]}; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### upv
proc g {n} {upvar 1 $n v; puts [info exists v]}
proc f {p} {if {$p} {g b; puts $b}; set b 5; g b; puts $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### dictset
proc f {p} {if {$p} {puts [dict get $b x]}; set b {x 5}; puts [dict get $b x]}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### lsetb
proc f {p} {if {$p} {lset b 0 1}; set b {5}; puts [lindex $b 0]}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### twocalls
proc f {p} {if {$p == 1} {puts $b; return}; if {$p == 2} {set b 5}; puts $b}
puts [catch {f 1} m]:$m; puts [catch {f 2} m]:$m; puts [catch {f 3} m]:$m
### vwait
proc f {p} {if {$p} {after 0 {puts late}; update}; set b 5; if {$b} {puts $b}}
f 1
### gotoloop
proc f {} {set i 0; while {$i < 3} {incr i; if {$i == 2} {puts $b; break}; if {$i == 5} {set b 5}}; puts end}
puts [catch f m]:$m
