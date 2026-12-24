proc x {} {return RAN}
proc p {} {
set x hi
set c [catch {return [string length $x]} e]
puts "$c <$e>"
}
p

