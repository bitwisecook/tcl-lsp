# #2614: Bytecode: empty foreach and lmap variable lists execute the body
puts [catch {foreach {} {x} {puts unexpected}} m]
puts $m
