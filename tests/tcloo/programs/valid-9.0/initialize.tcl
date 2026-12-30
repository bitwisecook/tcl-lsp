oo::class create C {initialize {proc h {} {return H}; variable cv 3}; method m {} {classvariable cv; return $cv}}
puts [[C new] m]
