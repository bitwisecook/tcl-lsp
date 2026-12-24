proc x {} {return RAN}
set x hi
set c [catch {return "a $x\n[list 1 2]"} e]
puts "$c <$e>"
