oo::class create Proxy {variable t; constructor {o} {set t $o}; method unknown {m args} {if {$m in {hi}} {return [$t $m {*}$args]}; next $m {*}$args}}
oo::class create T {method hi {x} {return $x}}
puts [[Proxy new [T new]] hi 3]
