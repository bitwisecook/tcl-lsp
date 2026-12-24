proc x {} {return RAN}
set x hi
set c [catch {return -level 0 $x} e]
puts "$c <$e>"
set c [catch {return -level 0 -code 7 $x} e]
puts "$c <$e>"
