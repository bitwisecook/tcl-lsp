proc f {} {upvar 0 ::n m; set m 77}
set n 41
f
puts $n
