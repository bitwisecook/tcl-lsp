oo::configurable create P {property x; variable x; constructor {} {set x 4}; method m {} {return $x}}
puts [[P new] configure -x]
