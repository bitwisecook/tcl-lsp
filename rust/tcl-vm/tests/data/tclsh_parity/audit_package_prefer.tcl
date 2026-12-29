# #3002: package prefer and its word.
puts [catch {package prefer} r]:$r
puts [catch {package pref x} r]:$r
puts [catch {package prefer latest y} r]:$r
puts [package prefer latest]
puts [package prefer stable]
