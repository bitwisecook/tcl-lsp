proc x {} {return RAN}
set x hi
set c [catch {error $x} e]
puts "$c <$e>"
set c [catch {error {$x}} e]
puts "$c <$e>"
