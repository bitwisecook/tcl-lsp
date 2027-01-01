# #2614: Bytecode: empty foreach and lmap variable lists execute the body
puts [catch {lmap {} {a} {puts unexpected}} m]
puts $m
