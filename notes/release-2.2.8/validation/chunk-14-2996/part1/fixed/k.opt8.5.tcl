namespace eval a {}
proc p {c} {set a:::b 1; if {$c} {puts 1}; puts "v=\$a:::b"}
p 0


# -------------
# optimised: 1 rewrite(s)
# O102  Forward literal load of 'a:::b' from its single reaching definition
