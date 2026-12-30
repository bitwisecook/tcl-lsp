namespace eval defs {proc say x {puts $x}; namespace path ::oo::define}
oo::class create M {superclass oo::class; definitionnamespace ::defs}
M create N {say hello; method z {} {return z}}
puts [[N new] z]
