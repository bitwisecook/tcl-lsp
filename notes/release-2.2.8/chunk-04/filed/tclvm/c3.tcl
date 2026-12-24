proc p {t} {if $t=="b" {return y}; return n}
puts [catch {p {"b"}} e]:$e
