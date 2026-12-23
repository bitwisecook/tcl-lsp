proc x {} {return RAN}
set x hi
set c [catch {return -code error $x} e o]
puts "$c <$e> $o"
