proc x {} {return RAN}
proc p {} {
set c [catch {return a\tb} e]
puts "$c <$e>"
}
p

