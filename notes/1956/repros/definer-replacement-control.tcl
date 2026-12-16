package require clay
::clay::define Existing {method ping {} {return real}}
proc ::clay::define args {return replacement}
set shadow [::clay::define Ghost {method ping {} {return impossible}}]
puts [list $shadow [info object isa class Ghost] [[Existing new] ping]]
