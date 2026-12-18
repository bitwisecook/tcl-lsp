namespace eval a {}
proc p {} {set a:::b 3; ; if 1 "puts \$a:::b"}
p


# -------------
# optimised: 1 rewrite(s)
# O126  Remove unused variable assignment
