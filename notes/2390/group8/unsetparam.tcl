proc p {a} {unset a; return [string length $a]}
puts [p 5]
