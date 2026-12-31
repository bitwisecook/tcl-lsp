import sys,os,subprocess,json,re
sys.argv=['p','9.0'];sys.path.insert(0,'/mnt/project-files/release-2.2.8/woo11');import p
D='/tmp/r/pol';W={}
M=p.MAKE['create']
for a,(s,c,call,call2) in {'class':('oo::define',['self method z args {return z}'],'C z 1','C f 1 2'),'classobj':('oo::objdefine',['method z args {return z}'],'C z 1','C f 1 2'),'inst':('oo::define',['method z args {return z}'],'[C new] z 1','[C new] n 1 2')}.items():
    for rk,r in p.routes(s,'C',c):
        for w,cl,cc in(('add',call,c),('chg',call2,[x.replace(' z ',' f ' if a!='inst' else ' n ') for x in c])):
            r2=dict(p.routes(s,'C',cc))[rk]
            t=M('C',['self method f {x} {return $x}','method n {x} {return $x}'],'oo::class')+r2.replace('@LATE@','')+cl+'\n';k=f'{a}.{rk}.{w}';os.makedirs(f'{D}/{k}',exist_ok=True)
            m=re.search(r'@SRC@(.*?)@END@',t,re.S)
            if m:open(f'{D}/{k}/inc.tcl','w').write(m[1]);t=t[:m.start()]+'source [file join [file dirname [info script]] inc.tcl]\n'+t[m.end():]
            open(f'{D}/{k}/main.tcl','w').write(t);W[k]=0
for b in('v227','p10q','p11w'):
    o=json.loads(subprocess.run(['/home/user/bin/tcl-'+b,'diag','--json','--dialect','tcl9.0']+[f'{D}/{k}/main.tcl' for k in W],capture_output=True,text=True).stdout)
    R={f['file'].split('/')[-2]:{x['code'] for x in f['diagnostics']}&{'W308','E002','E003'} for f in o};print(b)
    for a in('class','classobj','inst'):
        for w in('add','chg'):print('  ',a,w,[k.split('.')[1] for k in W if k.startswith(a+'.') and k.endswith(w) and R.get(k)])
bad=[k for k in W if subprocess.run(['/tmp/steward/bin/tclsh9.0',f'{D}/{k}/main.tcl'],capture_output=True).returncode];print('fails in tclsh',bad)
