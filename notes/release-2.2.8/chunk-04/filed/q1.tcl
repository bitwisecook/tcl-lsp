### g9
proc f {} {set a"b 1; append a"b 2; puts [set a"b]}
f
### g26
proc f {} {set {a"b} 1; append {a"b} 2; puts ${a"b}}
f
### g26l
proc f {} {lappend {a"b} 1; lappend {a"b} 2; puts ${a"b}}
f
### ret
proc f {} {set {a"b} 1; append {a"b} 2; return ${a"b}}
puts [f]
### sp
proc f {} {set {a b} 1; append {a b} 2; puts ${a b}}
f
### noapp
proc f {} {set {a"b} 1; puts ${a"b}}
f
