proc p {} {set x 3; puts \$x
}
p


# -------------
# optimised: 1 rewrite(s)
# O112  Eliminate switch (subject '1' always matches pattern '1')
