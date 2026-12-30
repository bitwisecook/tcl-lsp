proc p {x} {
  return [expr {1 && $x}]
}
puts [catch {p a} m]:$m:$errorCode
