C={
'B1':'proc f {n} {return old}\nset x [proc f {n} {return new}]\nset y [f 1]\nputs $y\n',
'B2':'proc f {n} {return old}\nif {[catch {proc f {n} {return new}}]} {puts bad}\nset y [f 1]\nputs $y\n',
'B3':'proc g {} {set x [proc f {n} {return new}]}\nproc f {n} {return old}\ng\nset y [f 1]\nputs $y\n',
'B4':'set x [proc llength {n} {return new}]\nset y [llength {a b}]\nputs $y\n',
'B5':'if {[catch {proc llength {n} {return new}}]} {puts bad}\nset y [llength {a b}]\nputs $y\n',
'B6':'if {[catch {rename llength {}}]} {puts bad}\nputs [catch {set y [llength {a b}]}]\n',
'B7':'proc f {n} {return old}\nset n f\nif {[catch {proc $n {n} {return new}}]} {puts bad}\nset y [f 1]\nputs $y\n',
'B8':'set n llength\nif {[catch {proc $n {n} {return new}}]} {puts bad}\nset y [llength {a b}]\nputs $y\n',
'B9':'proc f {n} {return old}\nset x [namespace eval :: {proc f {n} {return new}}]\nset y [f 1]\nputs $y\n',
'B10':'set x [eval {proc llength {n} {return new}}]\nset y [llength {a b}]\nputs $y\n',
'B11':'proc g {} {set x [proc llength {n} {return new}]}\ng\nset y [llength {a b}]\nputs $y\n',
'B12':'set x [if 1 {proc llength {n} {return new}}]\nset y [llength {a b}]\nputs $y\n',
}
