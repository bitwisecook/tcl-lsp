proc x {} {return RAN}
set x hi
set c [catch {return {$x [y] \n}} e]
puts "$c <$e>"
