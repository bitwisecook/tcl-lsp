C={
'P1':'set n llength\ninterp create $n\nputs [catch {llength abc}]\nputs [catch {set y [llength {a b}]}]\n',
'P2':'proc mk {n} {interp create $n}\nmk llength\nputs [catch {llength abc}]\n',
'P3':'proc mk {n} {interp create $n}\nmk llength\nset r [catch {set y [llength {a b}]} m]\nputs $r\n',
'P4':'interp create llength\nset r [catch {set y [llength {a b}]} m]\nputs $r\n',
'P5':'proc f {x} {return $x}\ninterp create f\nputs [catch {f 1}]\n',
'P6':'proc f {x} {return $x}\nproc mk {n} {interp create $n}\nmk f\nset r [catch {set y [f 1]} m]\nputs $r\n',
'P7':'proc f {x} {return $x}\ninterp create f\nset r [catch {set y [f 1]} m]\nputs $r\n',
'P8':'interp create k\nk eval {proc llength {x} {return z}}\nputs [llength {a b}]\n',
'P9':'interp create {k llength}\n',
}
