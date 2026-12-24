import json,re,subprocess
from abbr import ssh
L=json.load(open('L.json')); res={}
SK=('HTTP::respond','LB::detach','snatpool','pool p','event disable','HTTP::collect','TCP::collect','connect ','send ','recv ','HSL','ASM::','CACHE::','COMPRESS::','STREAM','after ','ILX','RESOLV','persist','ACCESS','active_members','members','sharedvar','X509')
ab=json.load(open('about.json'))
for k in 'oda':
    out={}
    lines=[(i,L[i][1][k]) for i in ab[k]['ok'] if not any(L[i][0].startswith(x) for x in SK)]
    # split in chunks so that one stop does not hide the rest
    rule=f'ltm rule /Common/tl228_AR{k} {{\nwhen HTTP_REQUEST {{\n    set s abc; set l {{a b}}; set k K; set x 0\n'
    for i,c in lines: rule+='    log local0. "AR|%d|[catch {%s} r]|$r"\n'%(i,c)
    rule+='}\n}\n'
    n=int(ssh('wc -l < /var/log/ltm').stdout)
    r=ssh(f'cat > /var/tmp/x.conf; tmsh load sys config merge file /var/tmp/x.conf 2>&1 | grep -i error; tmsh modify ltm virtual tl228_vsl rules {{ tl228_AR{k} }}',rule).stdout
    if r: print(k,r[:300])
    subprocess.run(['ssh','-o','BatchMode=yes','dev','curl -sk -m 5 -H "a: 1" -H "Cookie: a=1" https://192.0.2.228/x?a=1'],capture_output=True)
    import time;time.sleep(2)
    log=ssh(f"tail -n +{n+1} /var/log/ltm | grep tl228_AR{k}; tmsh modify ltm virtual tl228_vsl rules none").stdout
    for m in re.finditer(r'AR\|(\d+)\|(\d)\|(.*)',log): out[int(m[1])]=(m[2],m[3])
    print(k,'lines',len(lines),'logged',len(out)); 
    if len(out)<len(lines): print(log[-300:])
    res[k]=out
json.dump(res,open('abrun.json','w'))
for i in range(len(L)):
    o=res['o'].get(i)
    for k in 'da':
        v=res[k].get(i)
        if o and v and v!=o: print(k,L[i][0],'=>',L[i][1][k],'|',o,'|',v)
