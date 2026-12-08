proc p {c} {if {$c} {set y 1}; return $y}
puts [p 1]
puts [p 0]
