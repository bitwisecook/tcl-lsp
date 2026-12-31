oo::class create C {method go {} {return [{*}[callback Add 1] 2]}; method Add {a b} {expr {$a+$b}}}
puts [[C new] go]
