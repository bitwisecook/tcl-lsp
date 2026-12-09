proc p {l} {while {[llength $l]} {set k 9; break}; return $l}
puts [p kept]
