# #2748: Invalidate compiled imported commands when their targets change [open/null]
namespace eval a {proc f {} {return a1}; namespace export f}
namespace eval b {namespace import ::a::f; proc c {} {f}; proc d {} {lappend r [f]; lappend r [f]; set r}}
puts [b::c]; puts [b::d]
proc a::f {} {return a2}; puts [b::c][b::d]
proc a::f {x} {return a3$x}; puts [catch b::c m]$m
rename a::f a::g; puts [catch b::c m]$m
proc a::f {} {return a4}; puts [catch b::c m]$m
rename a::g {}; puts [catch b::c m]$m
namespace eval b {namespace import -force ::a::f}; puts [catch b::c m]$m
namespace eval s {namespace export len; proc len x {string length $x}}
namespace eval u {namespace import ::s::len; proc k {} {len abcd}}; puts [u::k]
interp alias {} ::s::len {} ::string repeat x; puts [catch u::k m]$m
namespace eval m {namespace export set; proc set args {return mine}}
namespace eval n {proc z {} {set q 5}}; puts [n::z]
namespace eval n {namespace import ::m::set}; puts [n::z]
rename m::set {}; puts [n::z]
namespace eval n {namespace forget ::m::*}; puts [n::z]
