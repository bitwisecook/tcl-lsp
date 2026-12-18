proc p {} {; return [eval {set vvv}]}
puts [p]


# -------------
# optimised: 1 rewrite(s)
# O126  Remove unused variable assignment
