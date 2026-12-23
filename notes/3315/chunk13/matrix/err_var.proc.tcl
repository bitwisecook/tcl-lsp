proc x {} {return RAN}
proc p {} {
set x hi
set c [catch {error $x} e]
puts "$c <$e>"
set c [catch {error {$x}} e]
puts "$c <$e>"
}
p

