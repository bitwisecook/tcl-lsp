set l {a b c}
for {set i 0} {$i < 5} {incr i} {}
puts "<[lrange $l $i end]>"
set r [lrange $l $i end]
puts "<$r>"
