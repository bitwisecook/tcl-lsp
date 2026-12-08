proc f {x} { set opt -novariables; subst $opt $x }
proc g {x} { set opt -novariables; set r [subst $opt $x] }
proc p {t} { set opt -novariables; return [subst $opt $t] }
proc cmd {} { return CMD }
set v VAR
set tmpl {[cmd] $::v}
puts "f: [f $tmpl]"
puts "g: [g $tmpl]"
puts "p: [p $tmpl]"
