proc p {} {set n 9223372036854775807; ; puts "value=[incr n 1]"}
p


# -------------
# optimised: 2 rewrite(s)
# O109  Eliminate dead store
# O100  Inline constant into string interpolation
