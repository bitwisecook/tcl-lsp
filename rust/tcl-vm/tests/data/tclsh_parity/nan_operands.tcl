# `NaN` as an operand, which 8.4 reads as any other double (#3485).
foreach e {
 {expr {"NaN" || 2}}
 {set x NaN; expr {$x && 0}}
 {set x NaN; expr {$x + 1}}
 {set x NaN; expr {-$x}}
 {set x NaN; expr {+$x}}
 {set x NaN; expr {!$x}}
 {set x NaN; expr {~$x}}
 {set x NaN; expr {abs($x)}}
 {set x NaN; expr {$x == 1}}
 {set x NaN; expr {$x}}
 {set x NaN; if {$x} {concat y}}
} {
 catch {proc p {} $e}; puts "$e => [catch p m] $m"
}
foreach w {NaN -nan} {
    foreach e {
        {$x+1} {-$x} {+$x} {!$x} {$x==1} {$x} {$x!=$x} {double($x)} {int($x)}
        {abs($x)} {$x && 1} {1?$x:0} {sqrt($x)} {pow($x,1)} {$x % 2} {2 << $x}
    } {
        set x $w
        puts "$w|$e => [catch {expr $e} m] $m"
    }
}
