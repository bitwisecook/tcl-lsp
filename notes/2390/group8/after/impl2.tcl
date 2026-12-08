proc d {n} { expr {$n * 2} }
puts [catch {d x} m]
puts [d 4]
