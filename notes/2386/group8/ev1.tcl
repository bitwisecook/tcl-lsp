proc p {l s} {eval $s; return $l}
puts [p 1 {set l 2}]
