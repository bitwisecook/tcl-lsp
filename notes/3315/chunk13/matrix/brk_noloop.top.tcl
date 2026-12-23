proc x {} {return RAN}
puts [catch {break} m]; puts <$m>; puts [catch {continue} m]; puts <$m>
puts end
