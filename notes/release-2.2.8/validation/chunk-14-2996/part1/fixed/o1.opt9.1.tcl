namespace eval a {}
proc p {} {; eval {puts 3}}
p


# -------------
# optimised: 2 rewrite(s)
# O109  Eliminate dead store
# O102  Forward literal load of 'a:::b' from its single reaching definition
