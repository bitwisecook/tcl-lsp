proc x {} {return RAN}
proc p {} {
foreach i {1 2} { puts [expr {[catch {break}] + 1}]; puts "x[catch {continue}]y" }
puts end
}
p

