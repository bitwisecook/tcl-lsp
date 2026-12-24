proc p {c} {if {$c} {puts yes} else {puts no}}
p {1==1}


# -------------
# optimised: 1 rewrite(s)
# O115  Remove redundant nested expr
