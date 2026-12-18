set n a
set k z
array set a {z 1 {$k} 2}
puts [list ${n}(z) $a(z) ${a(z)} $a($k) ${a($k)}]
