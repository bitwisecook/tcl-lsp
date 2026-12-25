# #3482: TclVM on Tcl 8.4 and 8.5: an unbraced condition fails when a letter a to f follows the quote (`if $t=="b"`)
proc p {t} {if $t=="b" {return y}; return n}
puts [catch {p {"b"}} e]:$e
proc p {t} {if $t=="ab" {return y}; return n}
puts [catch {p {"ab"}} e]:$e
proc p {t} {expr $t=="f0"}
puts [catch {p {"f0"}} e]:$e
proc p {t} {while $t=="a" {return y}; return n}
puts [catch {p {"a"}} e]:$e
