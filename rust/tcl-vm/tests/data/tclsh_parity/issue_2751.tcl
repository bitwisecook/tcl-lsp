# #2751: 9.1's `subst` names the substitutions to make as well as those to omit.
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s -> $c <$m>[expr {$c && [info tclversion] >= 8.6 ? " $::errorCode" : {}}]"}
set v VALUE
set w {$v [list a b] \x41}
foreach options {
    {} -nocommands -novariables -nobackslashes -commands -variables -backslashes
    {-commands -variables} {-variables -backslashes} {-commands -backslashes}
    {-commands -variables -backslashes} {-commands -nocommands} {-nocommands -commands}
    {-variables -novariables} {-commands -commands} {-nocommands -novariables}
    {-nocommands -novariables -nobackslashes} -c -v -b -n -no -noc -nov -nob -comm {}
    -bogus -- {-variables -bogus}
} {
    t [concat subst $options [list $w]]
}
t {subst}
t {subst -commands}
t {subst -variables -novariables}
proc p {} {set v local; list [subst -variables {$v [x]}] [subst -commands {$v [set v]}] [subst -backslashes {$v\t.}]}
t p
