set a(x) 5; set k 9
array for {k v} a {set a($k) 7}
puts $a(x)$k
