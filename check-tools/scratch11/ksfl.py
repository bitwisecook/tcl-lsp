import sys,os,re,subprocess,json,shutil
W='/mnt/project-files/release-2.2.8/woo11';sys.path.insert(0,W);sys.argv=['p',*['9.0','p11y','v227']]
import p
P=p.P;KS=[k for k in P if re.match(os.environ.get('ONLY','ksf\\.'),k) and '@SRC@' not in P[k]];D='/tmp/r/ksfl';shutil.rmtree(D,ignore_errors=True)
for k in KS:os.makedirs(f'{D}/{k}');open(f'{D}/{k}/main.tcl','w').write(P[k])
F={t:{f['file'].split('/')[-2]:{x['line'] for x in f['diagnostics'] if x['code']=='W308'} for f in json.loads(subprocess.run(['/home/user/bin/tcl-'+t,'diag','--json','--dialect','tcl9.0']+[f'{D}/{k}/main.tcl' for k in KS],capture_output=True,text=True).stdout)} for t in('v227','p10q','p11y')}
n=l=0
for k in KS:
    r=subprocess.run(['/tmp/steward/bin/tclsh9.0',f'{D}/{k}/main.tcl'],capture_output=True,text=True,timeout=10).stderr
    if not r.startswith('unknown method'):continue
    m=re.search(r'main\.tcl" line (\d+)\)',r);L=int(m[1]);n+=1
    a,b,c=(F[t].get(k,set()) for t in('v227','p11y','p10q'))
    if L in a and L not in b:l+=1;print(k,r.split('\n')[0],'line',L,'v227',a,'p10q',c,'p11y',b)
print(len(KS),'programs',n,'unknown method; true lost',l, 'v227',)
