proc x {} {return RAN}
proc p {} {
set c [catch {return $nosuch} e]
puts "$c <$e>"
}
p

