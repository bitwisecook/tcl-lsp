"""16 ways to source a helper that belongs to the renamed script: python3 p.py BUILD...  (servers /home/user/bin/tcl-lsp-server-BUILD). One letter per place: o ok, r refused, - nothing, B breaks (none allowed)."""
import sys;BU=sys.argv[1:]
import sys,os
sys.argv=['p','/x','8.6'];os.environ['KIND']='link';p='/mnt/project-files/release-2.2.8/wunrel/p.py';s=open(p).read();s=s[:s.rindex('main()')];g={'__file__':p,'__name__':'w'};exec(compile(s,p,'exec'),g)

D='[file dirname [info script]]';H='proc setcnt {} {set ::cnt 5}\nproc go {} {foreach n work {puts [$n]}}\nproc reg n {lappend ::r $n}\nproc rr {} {foreach n $::r {puts [$n]}}\n'
F={'join':f'source [file join {D} h.tcl]','cat':f'source {D}/h.tcl','catq':f'source "{D}/h.tcl"','dirvar':f'set dir {D}\nsource $dir/h.tcl','dirvarj':f'set dir {D}\nsource [file join $dir h.tcl]','norm':f'source [file normalize [file join {D} h.tcl]]','namevar':f'set hh h.tcl\nsource [file join {D} $hh]','up':f'uplevel #0 [list source [file join {D} h.tcl]]','ns':f'namespace eval :: {{source [file join {D} h.tcl]}}','ld':f'proc ld f {{uplevel #0 [list source $f]}}\nld [file join {D} h.tcl]','if':f'if {{[info commands go] eq ""}} {{source [file join {D} h.tcl]}}','enc':f'source -encoding utf-8 [file join {D} h.tcl]','argv':'source [file join [file dirname $argv0] h.tcl]','argvn':'source [file dirname [file normalize $argv0]]/h.tcl','script':'set s [info script]\nsource [file join [file dirname $s] h.tcl]','foreach':f'foreach f {{h}} {{source [file join {D} $f.tcl]}}'}
for k,s in F.items():
    o=[]
    for nm,(b,w,h) in {'var':('set cnt 3\n@\nsetcnt\nputs $cnt\n','cnt',0),'call':('@\nproc work {} {return 1}\ngo\n','work',0),'reg':('@\nproc work {} {return 1}\nreg work\nrr\n','work',0)}.items():
        if __import__('os').environ.get('DUMP'):__import__('pathlib').Path(__import__('os').environ['DUMP'],f'{k}-{nm}').mkdir(parents=True,exist_ok=True);[__import__('pathlib').Path(__import__('os').environ['DUMP'],f'{k}-{nm}',q1).write_text(t1) for q1,t1 in(('h.tcl',H),('b.tcl',b.replace('@',s)))]
        f={'h.tcl':H,'b.tcl':b.replace('@',s)};x=g['runall'](f,['b.tcl']);assert not x[0][0],x;q=[]
        for t in BU:
            g['S']='/home/user/bin/tcl-lsp-server-'+t;r=g['rename'](f,['b.tcl'],[w]);j=g['judge'](f,['b.tcl'],r,[w],x,{});q.append(t+':'+''.join({'ok':'o','BREAK':'B','refused':'r','none':'-'}[v] for v in j.values()))
        o.append(nm+' '+' '.join(q))
    print(f'{k:8}',' | '.join(o),flush=True)
