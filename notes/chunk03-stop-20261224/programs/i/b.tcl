proc p {flag} {set long 1; if "$flag" {puts $long}}
p {$long==1}
