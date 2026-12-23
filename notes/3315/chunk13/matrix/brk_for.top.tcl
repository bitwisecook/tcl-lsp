proc x {} {return RAN}
for {set i 0} {$i<3} {incr i} { if {[catch {continue}]} {puts "c$i"}; if {[catch {break}]} {puts "b$i"} }
puts end
