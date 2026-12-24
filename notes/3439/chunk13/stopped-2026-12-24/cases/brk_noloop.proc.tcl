proc x {} {return RAN}
proc p {} {
puts [catch {break} m]; puts <$m>; puts [catch {continue} m]; puts <$m>
puts end
}
p

