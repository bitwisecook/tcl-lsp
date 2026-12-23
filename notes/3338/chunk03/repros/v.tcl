proc p {s x} {set long(1) 1; if $s {puts $long(1)}}
p {$long(1)==1} 0
