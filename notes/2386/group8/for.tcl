proc p {l} {for {} {[llength $l]} {set l [lrange $l 1 end]} {}; return $l}
puts [p {1 2 3}]
