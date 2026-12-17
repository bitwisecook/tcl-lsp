proc fill {n} {upvar 1 $n a; set a(z) 1}
proc c {} {fill ::arr}
array set arr {y 2}
c
puts [lsort [array names arr]]
