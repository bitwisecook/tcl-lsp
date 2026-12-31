oo::class create C {constructor {} {link m {q n}}; method m {} {return m}; method n {} {return n}; method t {} {return [m][q]}}
puts [[C new] t]
