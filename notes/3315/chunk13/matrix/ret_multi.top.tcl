proc x {} {return RAN}
set c [catch {set y 4; return $y} e]
puts "$c <$e>"
