proc p {} {; if 1 "puts \$café"}
p


# -------------
# optimised: 1 rewrite(s)
# O126  Remove unused variable assignment
