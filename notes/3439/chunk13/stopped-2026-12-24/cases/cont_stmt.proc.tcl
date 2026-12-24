proc x {} {return RAN}
proc p {} {
foreach i {1 2 3} { catch {continue} m; puts "$i <$m>" }
puts end
}
p

