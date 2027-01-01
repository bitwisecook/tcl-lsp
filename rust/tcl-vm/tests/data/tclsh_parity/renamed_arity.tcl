# Argument-count errors of renamed commands, names that need quoting among
# them, of `array default` under its literal and its computed name (#3259),
# and the subcommands `clock` names.
proc t {l s} { catch {uplevel #0 $s} m; puts "$l: $m" }
proc u {l s} { catch $s m; puts "$l: $m" }
rename array arr2
foreach w {{set a} {get} {default} {default get} {default set a} {default set a b c} {def set a} {default get a b} {default exists a b}} {
    t top-$w "arr2 $w"
    u proc-$w "arr2 $w"
}
set d default
t computed {arr2 $d set a}
rename arr2 {my array}
foreach w {{set a} {default} {default set a}} { t spaced-$w "{my array} $w" }
t quoted {"my array" default set a}
rename {my array} array
t plain {array default set a}
t rooted {::array default set a}
interp alias {} al {} array default
interp alias {} al2 {} array
t alias1 {al set a}
t alias2 {al2 default set a}
proc {p q} {x} {}
interp alias {} {a z} {} {p q} 1
t proc {{p q}}
t alias3 {{a z} 2}
rename llength {l l}
t builtin {{l l} a b}
rename string {s t}
t member {{s t} length}
foreach s {m nosuch monotonic {monotonic x} mon} { catch "clock $s" m; if {[regexp {^[0-9]+$} $m]} {set m number}; puts "clock $s: $m" }
