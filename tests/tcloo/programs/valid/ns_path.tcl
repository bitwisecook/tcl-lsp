oo::class create C {constructor {} {namespace path [list {*}[namespace path] ::hh]}; method m {} {hello}}
namespace eval hh {proc hello {} {return hello}}
puts [[C new] m]
