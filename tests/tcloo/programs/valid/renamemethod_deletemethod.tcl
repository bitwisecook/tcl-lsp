oo::class create C {method a {} {return a}; method z {} {}}
oo::define C renamemethod a b
oo::define C deletemethod z
puts [[C new] b]
