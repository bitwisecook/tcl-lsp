namespace eval a {}
proc p {c} {if {$c} {set a:::b 1; puts $a:::b}; puts "v=\$a:::b"}
p 0


# -------------
# optimised: 2 rewrite(s)
# O125  Sink 'a:::b' into the branch(es) that use it — delete original
# O125  Sink 'a:::b' into branch — prepend in target body
