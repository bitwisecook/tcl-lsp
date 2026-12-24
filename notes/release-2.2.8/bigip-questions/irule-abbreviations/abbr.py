import json,re,subprocess,sys
R=json.load(open('../run/misc/abbr.json'))
def fix(c): return re.sub(r'\bdg\b','tl228_dg',re.sub(r'\bpool p\b','pool tl228_pool',re.sub(r'(members(?: -list)?|status p\w*) p\b',r'\1 tl228_pool',c)))
def body(o):
    b=o.strip(); b=b[len('when HTTP_REQUEST {'):-1]
    for pre in ('set s abc;set l {a b};','set s abc;','set l {a b};'):
        if b.startswith(pre): b=b[len(pre):]
    return b.strip()
L=[]
for c,o in R:
    d,a=body(o['']),body(o['--aggressive'])
    if any(x in c for x in ('after 100','drop','LB::detach','ASM::','CACHE::','COMPRESS::','connect ','send ','recv ','TCP::collect','HTTP::collect','event disable','HTTP::respond','LB::reselect','snatpool','sideband')): pass
    fs={'o':c,'d':d,'a':a}
    L.append((c,{k:fix(v).replace('set l {a b};','') for k,v in fs.items()}))
json.dump(L,open('L.json','w'))
def ssh(cmd,inp=''): return subprocess.run(['ssh','-F','ssh_config','lab3',cmd],input=inp,capture_output=True,text=True,errors='replace')
def load(name,lines):
    # lines: list of (idx,cmd); returns dict idx->loader error
    rule='ltm rule /Common/tl228_%s {\nwhen HTTP_REQUEST {\n    set s abc; set l {a b}; set k K; set x 0\n'%name
    for i,c in lines: rule+='    log local0. "AB|%d|[catch {%s} r]|$r"\n'%(i,c)
    rule+='}\n}\n'
    r=ssh(f'cat > /var/tmp/tl228_{name}.conf; tmsh load sys config merge file /var/tmp/tl228_{name}.conf 2>&1',rule).stdout
    return r
if __name__=='__main__':
    ssh('tmsh create ltm data-group internal tl228_dg type string records add { a { data b } } 2>/dev/null')
    out={}
    for k in 'oda':
        lines=[(i,f[k]) for i,(c,f) in enumerate(L)]; bad={}
        for it in range(40):
            r=load('AB'+k,lines)
            e=re.findall(r'tl228_AB\w:(\d+): error: (.*)',r)
            if not e:
                if 'error' in r.lower() or 'fail' in r.lower(): print(k,'OTHER',r[:600])
                break
            idx={lines[int(n)-3][0]:m for n,m in e if 0<=int(n)-3<len(lines)}
            if not idx: print(k,'unmapped',e[:3]);break
            bad.update(idx); lines=[l for l in lines if l[0] not in idx]
        out[k]={'bad':bad,'ok':[i for i,_ in lines],'it':it}
        print(k,'rounds',it+1,'refused',len(bad),'accepted',len(lines))
    json.dump(out,open('about.json','w'))
