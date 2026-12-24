proc id x {return $x}
proc c {} {return q}
proc p {} {
 set v b; set {o p} b; set a(k) b
 set r [id $v\ ]
 puts [id $v\ ]$r|
}
p
