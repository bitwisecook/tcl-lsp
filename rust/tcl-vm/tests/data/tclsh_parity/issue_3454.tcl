# #3454: `tcl opt` changes the spelling of a parenthesised number, `expr {(1.50)}`
set forms {{(1.50)} {(0x10)} {((1.50))} {1.50} {1?1.50:0} {1?(1.50):0} {(1?1.50:0)} {$a?(1.50):0} {$a?1.50:0} {(1.50)+0} {+(1.50)} {+1.50} {("1.50")} {" 1 "} {(" 1 ")} {({0x10})} {(true)} {($x)} {$x} {(1.50)==1.5} {(010)} {("abc")} {(1.50)?(0x10):0} {("0x10") eq "16"} {(0x10) ** 1} {$a?((0x10)):0} {$a&&(0x10)} {int((0x10))} {(1e3)}  {( 1.50 )} {(0b11)} {([set x])} {("[set x]")} {("1.5\x30")} {(1.50) ** 1} {((1.50) ** 1)} {0?0:(1.50)}}
foreach f $forms {
    set a 1; set x 0x10
    set c [catch {expr $f} direct]
    proc p {} "set a 1; set x 0x10; return \[expr {$f}\]"
    proc q {} "set a 1; set x 0x10; expr {$f}"
    proc r {} "set a 1; set x 0x10; set y \[expr {$f}\]; list \$y"
    catch p r1; catch q r2; catch r r3
    puts "$f => $direct | $r1 | $r2 | $r3"
}
if 1 {puts [expr {(1.50)}]}
proc p {} {if {(0x10)} {return y}}; puts [p]
