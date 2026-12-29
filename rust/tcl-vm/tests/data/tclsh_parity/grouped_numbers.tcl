# A number in parentheses is the result of a compiled `expr` as it was written (#3626).
set forms {{(1.50)} {(0x10)} {((1.50))} {1.50} {1?1.50:0} {1?(1.50):0} {(1?1.50:0)} {$a?(1.50):0} {$a?1.50:0} {(1.50)+0} {+(1.50)} {+1.50} {("1.50")} {" 1 "} {(" 1 ")} {({0x10})} {(true)} {($x)} {$x} {(1.50)==1.5} {(010)} {("abc")} {(1.50)?(0x10):0} {("0x10") eq "16"} {(0x10) ** 1} {$a?((0x10)):0} {$a&&(0x10)} {int((0x10))} {(1e3)}  {( 1.50 )} {(0b11)} {([set x])} {("[set x]")} {("1.5\x30")} {(1.50) ** 1} {((1.50) ** 1)} {0?0:(1.50)}
    {$a?(1.50):(2.50)} {!$a?(1.50):(2.50)} {1?(1.50):(2.50)} {$a?(0x10):$a+1} {$a?(0x10):(7)} {($a?(1.50):(2.50))}
    {(1)?(1.50):(2)} {$a?$a?(0x10):(2.50):(1.50)} {1?0x10 ** 1:1+1} {(-1.50)} {(0x10)eq"0x10"} {("a)(b")} {(1?"\x31.50":2)}}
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
set y [expr {(1.50)}]; puts $y
proc s {} {catch {expr {(1.50)}} m; return $m}; puts [s]
