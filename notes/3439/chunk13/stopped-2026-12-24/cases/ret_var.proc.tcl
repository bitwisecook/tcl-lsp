proc x {} {return RAN}
proc p {} {
set x hi
set c [catch {return $x} e]
puts "$c <$e>"
}
p

