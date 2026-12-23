proc x {} {return RAN}
proc p {} {
set i 0
while {$i<3} { incr i; puts "$i [catch {break} m] <$m>" }
puts end
}
p

