proc p {} {
  return [expr {1 * true}]
}
puts [catch {p} m]:$m
