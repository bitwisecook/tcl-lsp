proc f {} {upvar 0 ::n m; set m 77}
proc g {} {f}
set n 41
f
puts [catch {set n} e]$e
set n 3
puts $n
