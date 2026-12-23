proc p {flag} {set long 1; if "$flag && 1" {puts $long}}
p {$long==1}
