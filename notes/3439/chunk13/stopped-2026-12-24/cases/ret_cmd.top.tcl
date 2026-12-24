proc x {} {return RAN}
set x hi
set c [catch {return [string length $x]} e]
puts "$c <$e>"
