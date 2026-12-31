# as progs3, but only A defines `m`: the returned B answers through a forward, `unknown`, a mixin, a superclass or a definition of its own
from progs3 import S
A='oo::class create A {method m {} {return Am}; method a {} {return Aa}}\n'
O={'fwd':'oo::class create B {forward m string cat Bm; method b {} {return Bb}}\n','unk':'oo::class create B {method unknown {n args} {return "B:$n"}; method b {} {return Bb}}\n',
'mix':'oo::class create M {method m {} {return Mm}}\noo::class create B {mixin M; method b {} {return Bb}}\n','sup':'oo::class create Q {method m {} {return Qm}}\noo::class create B {superclass Q; method b {} {return Bb}}\n',
'odef':'oo::class create B {method b {} {return Bb}; constructor {} {oo::objdefine [self] method m {} {return Om}}}\n','late':'oo::class create B {method b {} {return Bb}}\noo::define B method m {} {return Lm}\n','ren':'oo::class create B {method zz {} {return Zm}; method b {} {return Bb}}\noo::define B renamemethod zz m\n'}
MK='proc mk {} {set o [A new]; set n o; foreach $n [list [B new]] {}; return $o}\n'
P={f'{k}.{l}':d+A+MK+s+'\n' for k,s in S.items() for l,d in O.items()}
