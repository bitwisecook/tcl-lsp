proc p {flag x} {foreach q {1 2} {set long $q; if {$x} {puts $long}; if $flag {puts b}}}
p {$long==1} 0
