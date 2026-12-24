proc x {} {return RAN}
set c [catch {return --} e]
puts "$c <$e>"
set c [catch {return -- x} e]
puts "$c <$e>"
set c [catch {return -code} e]
puts "$c <$e>"
