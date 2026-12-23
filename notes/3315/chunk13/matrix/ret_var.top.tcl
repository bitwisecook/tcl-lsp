proc x {} {return RAN}
set x hi
set c [catch {return $x} e]
puts "$c <$e>"
