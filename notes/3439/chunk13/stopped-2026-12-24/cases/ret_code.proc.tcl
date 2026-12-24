proc x {} {return RAN}
proc p {} {
set x hi
set c [catch {return -code error $x} e]
puts "$c <$e>"
set c [catch {return -code break $x} e]
puts "$c <$e>"
}
p

