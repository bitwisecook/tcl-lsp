proc x {} {return RAN}
set c [catch {return a\tb} e]
puts "$c <$e>"
