proc p {s x} {set long 1; if {$x} {if $s {puts $long}}}
p {$long==1} 1
