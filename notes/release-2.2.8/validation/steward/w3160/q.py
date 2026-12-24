import sys,itertools;sys.path.insert(0,'../w299');import val
P={}
sp=['a::b','a:::b','a::::b','::a::b',':::a::b','::a::::b']
for x,y in itertools.permutations(sp,2):
    k=f'{x}|{y}'
    P[k+'.1']=f'namespace eval a {{}}\nproc p {{}} {{set {x} 3; set {y} 4; if 1 "puts \\${x}"; puts ${{{x}}}; set {x} 5; incr {y}; puts [set {x}]}}\np'
    P[k+'.2']=f'namespace eval a {{}}\nset {x} 3\nputs [set {y}]\nset {x} 4\nset {y} 6\nputs [set {x}]\nproc w {{}} {{set {y} 9}}\nset {x} 1\nw\nputs [set {x}]'
val.go(P,sys.argv[1:],('8.4','8.6','9.1'))
