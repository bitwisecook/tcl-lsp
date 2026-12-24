proc q {cb} {foreach x {a b c} {$cb; return 5}; puts after; return none}
puts [q break]
