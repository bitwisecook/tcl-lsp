proc x {} {return RAN}
foreach i {1 2} { catch {break} m; puts "$i <$m>" }
puts end
