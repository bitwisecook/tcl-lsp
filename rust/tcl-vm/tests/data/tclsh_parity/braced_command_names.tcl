# A braced command word is a name: neither `[`, `$` nor `\` in it means anything.
proc {[magic x]} args {return "ok $args"}
proc {$v} args {return "dollar $args"}
proc {a\ b} args {return "bs $args"}
puts [catch {{[magic x]}} m]:$m
puts [catch {{[magic x]} 1 2} m]:$m
puts [catch {{$v} 1 2} m]:$m
puts [catch {{a\ b} 1 2} m]:$m
{[magic x]}
puts [{[magic x]} 3]
proc q {} {{[magic x]} 4}
puts [q]
proc q2 {} {{$v} 4}
puts [q2]
puts [\[magic\ x\] 5]
puts [catch {{[nomagic x]} 1} m]:$m
puts [catch {{$nov} 1} m]:$m
if {[{[magic x]}] ne ""} {puts yes}
eval {{[magic x]} 5}
puts [eval {{[magic x]} 5}]
