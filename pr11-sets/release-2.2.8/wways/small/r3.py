"""The rule "no rename by the class of a returned object where two classes have the name": other owners of the name, and other ways of the value.
python3 r3.py SERVER 8.6 ; BREAK must be 0 or not new against v2.2.7 (PART=0/2: half)"""
import sys,os;sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..','woren'))
import renlib;from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','Zfresh' if w[0].isupper() else 'zfresh')]
A='oo::class create A {\n method sum {} {puts a}\n method two {} {puts a2}\n}\n'
# who else answers to `sum`; %s-free scripts that define `other` and give a command that returns such an object
O={'class':('oo::class create B {\n method sum {} {puts b}\n}\n','[B new]'),
'sub':('oo::class create B {\n superclass A\n method sum {} {puts b; next}\n}\n','[B new]'),
'inherit':('oo::class create B {\n superclass A\n}\n','[B new]'),
'super':('oo::class create S {\n method sum {} {puts s}\n}\noo::class create B {\n superclass S\n}\n','[B new]'),
'mixin':('oo::class create M {\n method sum {} {puts m}\n}\noo::class create B {\n mixin M\n}\n','[B new]'),
'objdef':('oo::class create B {}\nproc nb {} {set q [B new]; oo::objdefine $q method sum {} {puts q}; return $q}\n','[nb]'),
'define':('oo::class create B {}\noo::define B method sum {} {puts b}\n','[B new]'),
'defloop':('oo::class create B {}\nforeach m {sum two} {oo::define B method $m {} {puts b}}\n','[B new]'),
'forward':('oo::class create B {\n forward sum puts f\n}\n','[B new]'),
'renamem':('oo::class create B {\n method old {} {puts b}\n renamemethod old sum\n}\n','[B new]'),
'unknown':('oo::class create B {\n method unknown {n args} {puts "u $n"}\n}\n','[B new]'),
'ensemble':('namespace eval ens {proc sum {} {puts e}; namespace export sum; namespace ensemble create}\n','ens'),
'ensmap':('proc es {} {puts e}\nnamespace eval ens {namespace ensemble create -map {sum ::es}}\n','ens'),
'proc':('proc pr {m} {puts "p $m"}\n','pr'),
'alias':('proc pr {m} {puts "p $m"}\ninterp alias {} al {} pr\n','al'),
'metaclass':('oo::class create MC {\n superclass oo::class\n method sum {} {puts mc}\n}\nMC create B {}\n','B'),
'classmeth':('oo::class create B {\n self method sum {} {puts cm}\n}\n','B'),
'none':('','[A new]')}
# how the value reaches `$o sum`; @ is the other object
U={'plain':'proc mk {c} {if {$c} {return [A new]}; return @}\nset o [mk %d]\n$o sum\n',
'direct':'proc mk {c} {if {$c} {return [A new]}; return @}\n[mk %d] sum\n',
'copy':'proc mk {c} {if {$c} {return [A new]}; return @}\nset p [mk %d]\nset o $p\n$o sum\n',
'arg':'proc mk {c} {if {$c} {return [A new]}; return @}\nproc use {x} {$x sum}\nuse [mk %d]\n',
'array':'proc mk {c} {if {$c} {return [A new]}; return @}\nset h(k) [mk %d]\n$h(k) sum\n',
'single':'proc mk {} {return [A new]}\nproc mk2 {} {return @}\nset o [mk]\nif {!%d} {set o [mk2]}\n$o sum\n',
'swapped':'proc mk {} {A new}\nproc oth {} {return @}\nif {!%d} {rename mk {}; rename oth mk}\nset o [mk]\n$o sum\n',
'method':'oo::class create F {\n method mk {c} {if {$c} {return [A new]}; return @}\n method go {c} {[my mk $c] sum}\n}\n[F new] go %d\n',
'state':'oo::class create F {\n variable o\n constructor {c} {if {$c} {set o [A new]} else {set o @}}\n method go {} {$o sum}\n}\n[F new %d] go\n',
'late':'proc mk {} {A new}\nset o [mk]\nset n o\nif {!%d} {set $n @}\n$o sum\n',
'eval':'proc mk {s} {eval $s}\nset o [mk [expr {%d ? {A new} : {return @}}]]\n$o sum\n'}
for k,(d,v) in O.items():
    for u,t in U.items():
        for c in(0,1):
            b=t.replace('@',v)%c;i=b.index('\n')+1;s='source [file join [file dirname [info script]] %s]\n'
            add(f'{u}-{k}-{c}',A+d+b,'sum')
            if u in('plain','copy','arg','swapped'):add(f'{u}-{k}-{c}-two','--- a.tcl\n'+A+'--- lib.tcl\n'+d+b[:b.rindex('\nset ')+1 if '\nset ' in b else i]+'--- main.tcl\n'+s%'a.tcl'+s%'lib.tcl'+b[b.rindex('\nset ')+1 if '\nset ' in b else i:],'sum')
if os.environ.get('PART'):
    i,k=map(int,os.environ['PART'].split('/'));K=sorted(renlib.P);[renlib.P.pop(x) for x in K[:] if K.index(x)%k!=i]
if __name__=='__main__':main()
