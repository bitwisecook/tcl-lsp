proc x {} {return RAN}
proc p {} {
foreach i {1 2} { set c [catch {catch {break} n} m]; puts "$i $c $m $n" }
puts end
}
p

