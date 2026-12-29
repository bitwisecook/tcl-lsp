oo::singleton create S {variable v; constructor {{x 2}} {set v $x}; method g {} {return $v}}
puts [[S new] g]
