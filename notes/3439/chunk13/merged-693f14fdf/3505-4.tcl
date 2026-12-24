proc id x {return $x}
proc c {} {return q}
proc p {} {
 set v b; set {o p} b; set a(k) b
 puts <[id $v\ ]>
 puts <[id $v\ ][id x]>
}
p
