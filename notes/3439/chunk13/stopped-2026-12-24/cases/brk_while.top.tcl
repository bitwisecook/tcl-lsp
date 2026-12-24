proc x {} {return RAN}
set i 0
while {$i<3} { incr i; puts "$i [catch {break} m] <$m>" }
puts end
