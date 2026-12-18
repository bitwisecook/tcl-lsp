proc p {} {; if 1 "puts \$a(x)"}
p


# -------------
# optimised: 1 rewrite(s)
# O126  Remove unused variable assignment
