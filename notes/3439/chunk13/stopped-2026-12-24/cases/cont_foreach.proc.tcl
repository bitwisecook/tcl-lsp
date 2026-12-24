proc x {} {return RAN}
proc p {} {
foreach i {1 2 3} { set c [catch {continue}]; puts "$i $c" }
puts end
}
p

