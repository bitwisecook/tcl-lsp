proc setn {} {set ::n 5}
set n 41
puts [eval {setn}]
puts $n
