proc x {} {return RAN}
set x hi; set k error
set c [catch {return -code $k $x} e]
puts "$c <$e>"
