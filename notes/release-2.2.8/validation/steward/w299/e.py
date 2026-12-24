import sys;from val import go
go({'a':'proc f {} {puts called; return 0}; proc p {} {if {1} {puts a} elseif [f] {puts b}}; p','b':'proc p {} {set x 0; if {[set x 1] == 5} {puts a} elseif $x==1 {puts yes} else {puts no}}; p','c':'proc p {a} {set i 0; if {$a} {set r $i; puts $r} elseif [set i 5] {puts b}}; p 1'},sys.argv[1:],('8.4','8.6','9.1'))
