proc id x {return $x}
proc c {} {return q}
proc p {} {
 set v b; set {o p} b; set a(k) b
 set r [id $a(k)\ ]
 puts [id $a(k)\ ]$r|
}
p
