proc p {t} {while $t<"b" {return y}; return n}
puts [catch {p 1} e]:$e
