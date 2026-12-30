oo::class create Stack {variable s; constructor {} {set s {}}; method push {x} {lappend s $x}; method size {} {llength $s}; method puts {x} {puts $x}; method set {x} {set s $x}; method unset {} {unset s}}
set k [Stack new]; $k push 1; puts [$k size]; $k puts 4; $k set {}; $k unset
