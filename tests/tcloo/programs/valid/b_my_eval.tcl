oo::class create C {variable z; method m {} {my eval {set z 3}; return $z}}
puts [[C new] m]
