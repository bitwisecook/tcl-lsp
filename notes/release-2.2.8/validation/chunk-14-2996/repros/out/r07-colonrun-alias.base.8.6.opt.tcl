namespace eval a {}
proc p {} {; ; if 1 "puts \$a:::b"}
p


# -------------
# optimised: 2 rewrite(s)
# O126  Remove unused variable assignment
# O126  Remove unused variable assignment
