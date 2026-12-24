G='proc get {vn} {upvar 1 $vn v; return $v}\n'
C={
'H1':G+'proc c {k} {set loc 4; return [$k loc]}\nputs [c get]\n',
'H2':G+'proc c {k} {set loc 4; $k loc}\nputs [c get]\n',
'H3':G+'proc c {k} {set loc 4; puts [$k loc]; return 1}\nputs [c get]\n',
'H4':G+'proc c {k} {set loc 4; if {[$k loc] == 4} {return y}; return n}\nputs [c get]\n',
'H5':G+'proc c {k} {set loc 4; set r [$k loc]; return $r}\nputs [c get]\n',
'H6':G+'proc c {k} {set loc 4; set n loc; set r [$k $n]; return $r}\nputs [c get]\n',
'H7':'proc rd {} {upvar 1 loc v; return $v}\nproc c {k} {set loc 4; set r [$k]; return $r}\nputs [c rd]\n',
'H8':'proc rd {} {upvar 1 loc v; return $v}\nproc c {k} {set loc 4; $k}\nputs [c rd]\n',
'H9':'proc rd {} {upvar 1 loc v; return $v}\nproc c {k} {set loc 4; return [expr {[$k] + 1}]}\nputs [c rd]\n',
'H10':'proc rd {a b} {upvar 1 loc v; return [string compare $a $b$v]}\nproc c {k} {set loc 4; return [lsort -command $k {b a}]}\nputs [c rd]\n',
}
