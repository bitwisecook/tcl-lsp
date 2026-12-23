proc p {} {set live 3; return [eval "set live"]}
puts [p]
