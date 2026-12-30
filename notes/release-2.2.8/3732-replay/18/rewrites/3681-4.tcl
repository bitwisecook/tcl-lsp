proc run {c name1 name2 op} {eval "list $c"}
set x 5
trace add variable ::tv write {run {[set ::x 9]}}
set ::tv 1
if {$x == 5} {puts still} else {puts changed}
