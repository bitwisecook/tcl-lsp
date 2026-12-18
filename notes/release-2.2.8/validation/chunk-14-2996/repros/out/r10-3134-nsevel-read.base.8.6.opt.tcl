namespace eval a {}
proc p {} {; puts [namespace eval a {set b}]}
p


# -------------
# optimised: 1 rewrite(s)
# O126  Remove unused variable assignment
