proc x {} {return RAN}
proc p {} {
foreach i {1 2} { set c [catch {foreach j {1 2} {puts "$i$j"; break}; set k 5} m]; puts "$i $c $m" }
puts end
}
p

