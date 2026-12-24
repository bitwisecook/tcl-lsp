# What errorInfo says of a script that does not parse, by the command that ran it (#2172, #2183, #3247, #3268).
set O "\{"; set C "\}"; set B "\["; set D "\]"
foreach s {"puts BlistOaCObC" "puts Blist OaCOb" "puts Blist OaCOb" "puts Blist \"a\"b" "puts Blist OaCbD" "puts QBlist OaCbQ" "set x aBlist \"a\"b" "puts Blist OaCb; list" "puts Blist a \"b" "puts Blist a Blist OcCd" "puts Blist a ObC" "expr OBlist OaCbC" "puts Blist OaC \$x(b" "puts \$OaC \$Oa" "puts Blist a;list OaCb" "puts B" "puts Blist OaC" "puts Blist OaCb C D" "puts Blist OaC\nlist Ob" "expr O1+BC" "ifx OaCb" "puts Blist O*COa" "puts Blist O*COaCb"} {
 set s [string map [list O $O C $C B $B D $D Q \"] $s]
 puts "$s| [catch $s m] $m | $errorInfo" 
 proc p {} $s
 puts "P| [catch p m] $m | $errorInfo" 
 if {$tcl_version > 8.4} {puts "S| [catch {subst $s} m] $m"}
}
set b "puts \"a"; set c {error x}; set d "set q 1; puts \"a"
proc p {} {global b; time $b}
foreach s {{time $b} {time $c} {time {error x}} {time $d} p {time {error x} 2}} { set errorInfo -; catch $s m; puts "$s => $errorInfo"}
set b "puts \"a"
foreach c {{catch $b m} {eval $b} {uplevel #0 $b} {uplevel 1 $b} {if 1 $b} {proc p {} $::b; p} {namespace eval x $b} {foreach x 1 $b} {eval puts hi\; $b} {eval list "\{a\}b"}} {
 set errorInfo -
 catch $c m; puts "$c => $m| $errorInfo"
}
