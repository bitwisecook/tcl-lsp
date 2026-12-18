set n 0
time {incr n}
set first $n
time {incr n} 010
set positive $n
time {incr n} -010
time {incr n} 0
puts [list $first $positive $n]
