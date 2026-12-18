proc p {} {; if 1 "puts \x24x"}
p


# -------------
# optimised: 1 rewrite(s)
# O126  Remove unused variable assignment
