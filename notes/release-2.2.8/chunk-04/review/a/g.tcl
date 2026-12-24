### eager1
proc f {} {puts called; return 0}
proc p {} {if {1} {puts a} elseif [f] {puts b}}
p
### eager2
proc f {} {puts called; return 0}
proc p {} {set x 3; if {$x == 3} {puts a} elseif [f] {puts b} else {puts c}; if {$x == 4} {puts a} elseif {$x == 3} {puts d} elseif "[f] == 0" {puts b}}
p
### eager3
proc p {} {set i 0; if {1} {puts a} elseif [incr i] {puts b}; puts $i}
p
### eager4
proc p {} {set i 0; if {[incr i] == 1} {puts a} elseif $i==0 {puts b}; if {$i == 5} {} elseif [incr i]==2 {puts two}; puts $i}
p
### eager5
proc p {a} {set i 0; if {$a} {puts a} elseif [incr i]==1 {puts b}; if {$i == 1} {puts one} else {puts zero}; puts $i; puts "i$i"}
p 1; p 0
### eager6
proc p {a} {set i 0; if {$a} {set r $i; puts $r; puts [expr {$i + 1}]} elseif [set i 5] {puts b}}
p 1; p 0
### eager7
proc p {a} {set i 0; if {$a} {puts "a$i"} elseif [incr i]==1 {puts b}}
p 1; p 0
### eager8
proc p {a} {set i 0; if {$a && $i == 0} {puts zero} elseif [incr i]==1 {puts b}}
p 1; p 0
### inlist
proc p {} {set k "a \{ b"; return [expr {1 in $k}]}
if {$tcl_version > 8.4} {puts [catch p m]:$m; puts [catch {expr {1 in "\{"}} m]:$m; puts [catch {expr {1 ni {"a"b}}} m]:$m}
### sw
proc p {} {set l abc; switch $l {abc {puts y} default {puts n}}; switch -exact -- $l$l {abcabc {puts y}}}
p
### whl
proc p {} {set l 1; while $l {puts x; break}; while "$l" {puts x; break}; for {} $l {} {puts z; break}}
p
### catch_try
proc p {} {set l abc; catch $l m; puts $m; catch {error $l} $l; puts $abc; foreach x abc $l}
puts [catch p m]:$m
### o102_other
proc p {} {set l 5; set m abc; string length $m; foreach {a b} $l {puts $a}; lappend q $m; eval puts $m; return $q}
puts [p]
