oo::class create C {forward f break; method m {} {foreach i {1 2 3} {set v $i; my f; set v 9}; return $v}}
puts [[C new] m]
