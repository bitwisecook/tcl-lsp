oo::class create C {variable v; method s {} {set v 1}; method u {} {unset -nocomplain v}; method e {} {info exists v}}
set c [C new]; $c s; $c u; puts [$c e]
