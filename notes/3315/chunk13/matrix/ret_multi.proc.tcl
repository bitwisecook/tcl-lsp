proc x {} {return RAN}
proc p {} {
set c [catch {set y 4; return $y} e]
puts "$c <$e>"
}
p

