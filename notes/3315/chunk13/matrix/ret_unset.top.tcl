proc x {} {return RAN}
set c [catch {return $nosuch} e]
puts "$c <$e>"
