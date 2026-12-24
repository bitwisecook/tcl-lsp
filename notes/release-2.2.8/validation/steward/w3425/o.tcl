proc p n {try {} on ok r {puts $r}
return z}
puts [p 4]


# -------------
# optimised: 1 rewrite(s)
# O126  Remove unused variable assignment
