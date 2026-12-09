proc p {l} {for {set l {}} {[llength $l]} {} {}; return $l}
puts [p {1 2 3}]
