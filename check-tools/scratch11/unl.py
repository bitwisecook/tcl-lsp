import sys,os
sys.argv=['p','/x','8.6'];os.environ['KIND']='link';p='/mnt/project-files/release-2.2.8/wunrel/p.py';s=open(p).read();s=s[:s.rindex('main()')];g={'__file__':p,'__name__':'w'};exec(compile(s,p,'exec'),g)
A='proc work {} {return 1}\nputs [work]\n'
P={'var':({'a.tcl':A,'b.tcl':'proc work {} {return 0}\nset n work\nputs [$n]\n'},['a.tcl','b.tcl']),
'eval':({'a.tcl':A,'b.tcl':'proc work {} {return 0}\nputs [eval work]\nset c work\nputs [eval $c]\n'},['a.tcl','b.tcl']),
'nodef':({'a.tcl':A,'b.tcl':'puts [work]\n'},['a.tcl']),
'sub':({'a/m.tcl':A,'b/m.tcl':'proc work {} {return 0}\nforeach n {work} {puts [$n]}\n'},['a/m.tcl','b/m.tcl']),
'oo':({'a.tcl':'oo::class create C {method work {} {return 1}}\nputs [[C new] work]\n','b.tcl':'oo::class create C {method work {} {return 0}}\nset m work\nputs [[C new] $m]\n'},['a.tcl','b.tcl']),
'cls':({'a.tcl':'oo::class create C {method work {} {return 1}}\nputs [[C new] work]\n','b.tcl':'oo::class create C {method work {} {return 0}}\nset c C\nputs [[$c new] work]\n'},['a.tcl','b.tcl']),
'gvar':({'a.tcl':'set work 1\nputs $work\n','b.tcl':'set work 0\nset v work\nputs [set $v]\n'},['a.tcl','b.tcl']),
'share':({'h.tcl':'proc hh {} {}\n','a.tcl':'source [file join [file dirname [info script]] h.tcl]\n'+A,'b.tcl':'source [file join [file dirname [info script]] h.tcl]\nproc work {} {return 0}\nset n work\nputs [$n]\n'},['a.tcl','b.tcl']),
'plain':({'a.tcl':A,'b.tcl':'proc work {} {return 0}\nputs [work]\n'},['a.tcl','b.tcl'])}
for k,(f,m) in P.items():
    o=[]
    for t in ['v227','rust','p10z','f11a','f11b']:
        g['S']='/home/user/bin/tcl-lsp-server-'+t;w='C' if k=='cls' else 'work';b=g['runall'](f,m);r=g['rename']({**f},['a/m.tcl'] if k=='sub' else ['a.tcl'],[w]);j=g['judge'](f,m,r,[w],b,{});r0=list(r.values())[0];o.append(f"{t}={'/'.join(sorted(set(j.values())))}"+(':'+','.join(sorted({e[0] for e in r0[1]})) if r0[0]=='edits' else ''))
    print(f'{k:6}','  '.join(o),flush=True)
