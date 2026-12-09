proc q {t} { set opt -novariables; puts "q: [subst $opt $t]" }
proc c {t} { set opt -novariables; if {[subst $opt $t] eq {CMD $::v}} { return "c: CMD \$::v" }; return "c: other" }
proc d {t} { set opt -novariables; set r [string length [subst $opt $t]] }
proc s {t} { set o -novariables; set r [set o -nocommands][subst $o $t] }
proc cmd {} { return CMD }
set v VAR
set tmpl {[cmd] $::v}
q $tmpl
puts [c $tmpl]
puts "d: [d $tmpl]"
puts "s: [s $tmpl]"
