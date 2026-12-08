proc p {a} {return [string index abc $a]}
puts [catch {puts [p bogus]} m]; puts $m
puts [p 1]
