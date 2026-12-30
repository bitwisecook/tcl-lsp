oo::class create C {constructor {} {proc hlp {} {return pp}}; method m {} {hlp}}
puts [[C new] m]
