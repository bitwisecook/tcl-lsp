namespace eval a {oo::class create N {method x {} {return ax}}}
namespace eval b {oo::class create N {method y {} {return by}}}
puts [[a::N new] x][[b::N new] y]
