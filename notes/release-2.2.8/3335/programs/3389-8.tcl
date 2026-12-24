proc do {body args} {set t 0; foreach t $args {break}; catch {uplevel 1 [list if $t {puts y}]}; uplevel 1 $body}
do {puts b}
