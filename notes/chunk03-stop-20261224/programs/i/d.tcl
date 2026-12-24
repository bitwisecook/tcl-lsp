proc p {flag x} {set long 1; if {$x} {if $flag {puts a}; puts $long}}
p {$long==1} 1
