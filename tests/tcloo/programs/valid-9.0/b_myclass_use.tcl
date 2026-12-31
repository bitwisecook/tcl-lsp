oo::class create C {self method mk {} {return mk}; method m {} {return [myclass mk]}; self export mk}
puts [[C new] m]
