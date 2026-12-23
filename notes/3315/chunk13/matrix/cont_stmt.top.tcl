proc x {} {return RAN}
foreach i {1 2 3} { catch {continue} m; puts "$i <$m>" }
puts end
