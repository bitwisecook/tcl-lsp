proc p {} {set a 5; puts [catch {array set a {k 1 j 2}} m]:$m}
p
