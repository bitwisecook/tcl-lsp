proc x {} {return RAN}
set x hi
catch {return $x} e
puts "<$e>"
