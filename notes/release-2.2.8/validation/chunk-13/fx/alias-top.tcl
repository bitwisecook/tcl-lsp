set n 40; set name n
puts [list alias [incr $name] $n]
set name name
puts [list selfname [catch {incr $name} msg] $msg]
puts [list lit [incr n] [incr n 2] $n]
set {$n} 1
puts [list litbraceddollar [incr {$n}] [set {$n}] $n]
