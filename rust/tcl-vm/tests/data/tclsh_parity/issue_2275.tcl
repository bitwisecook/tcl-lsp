# #2275: tclvm: child interpreter commands lack alias and aliases subcommands
interp create child
puts [child alias foo list]
puts [child aliases]
puts [child eval {foo x y}]
