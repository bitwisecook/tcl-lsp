# p.py new old...: W210/W211/W220 next to upvar, namespace upvar, variable, global and my varname with literal and computed names.
# Tcl decides: a store is used when a read trace fires on it (through any alias) before it is overwritten or the frame ends.
import subprocess,itertools,sys,re,os,collections
from concurrent.futures import ThreadPoolExecutor
AL={'no':'','upl':'upvar 1 o v','upc':'upvar 1 $n v','upd':'upvar 1 o $m','up0':'upvar 0 v w','up0r':'upvar 0 w v','up0c':'upvar 0 $k w','up0d':'upvar 0 v $m','nsl':'namespace upvar ::ns nv v','nsw':'namespace upvar ::ns nv w','nsc':'namespace upvar ::ns $n v','nsd':'namespace upvar ::ns nv $m','var':'variable v','varc':'variable $m','glo':'global v','gloc':'global $m',
 'myl':'my varname z','myv':'my varname v','myc':'my varname $m','myu':'upvar 0 [my varname z] v','myw':'upvar 0 [my varname z] w','upx':'upvar 1 {*}$l'}
ST={'set':'set v 1','br':'if {$c} {set v 1}','brc':'if {$c} {set v 1; set u 2}','two':'set v 1\nset v 2','call':'set v [h]','brh':'if {$c} {set v [h]}','bru':'if {$c} {set v [$c x]}','lp':'foreach q $l {set v [h]}','lpt':'foreach q $l {tailcall h}\nset v [h]','ift':'if {$c>5} {return 2}\nset v [h]','bri':'if {$c} {foreach q $l {tailcall h}\nset v [h]}','none':''}
RD={'no':'','rd':'puts $v','rw':'catch {puts $w}','br':'if {$c} {puts $v}','name':'h v','hm':'h $m','wr':'set w 5'}
W={'before':0,'after':1}
P={}
for (a,aa),(s,ss),(r,rr),o,k in itertools.product(AL.items(),ST.items(),RD.items(),W,('proc','meth')):
    if (a.startswith('my'))!=(k=='meth') and a!='no':continue
    if a=='no' and o=='after':continue
    b='\n'.join(x for x in ([aa,ss,rr] if o=='before' else [ss,aa,rr]) if x)
    head='namespace eval ns {variable nv 3}\nproc h args {return 1}\nset o 1\n'
    if k=='proc':t=head+'proc p {c n m k l} {\n%s\nreturn 1\n}\nputs [catch {p 1 o q v {o v}} r]$r\n'%b
    else:t=head+'oo::class create C {\nmethod p {c n m k l} {\n%s\nreturn 1\n}\n}\nputs [catch {[C new] p 1 o q v {o v}} r]$r\n'%b
    P[f'{a}.{s}.{r}.{o}']=t
V='8.6';bins=sys.argv[1:];K=sorted(P);os.makedirs('t',exist_ok=True)
for k in K:open(f't/{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f't/{k}.tcl'],capture_output=True,text=True,timeout=20);return k,'no such variable' in r.stdout+r.stderr,(r.stdout+r.stderr).strip()[-60:]
with ThreadPoolExecutor(5) as e:T={k:(w,x) for k,w,x in e.map(tc,K)}
S={}
for b in bins:
    S[b]=set()
    def go(L):return subprocess.run(['nice','../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(5) as e:
        for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]):S[b]|={(k,c,v) for k,c,v in re.findall(r"t/(\S+)\.tcl:\d+:\d+: \w+ +(W210|W211|W220|W213|W214) +\S+ '([^']*)'",o) if v in 'vwu'}
n=bins[0];print(len(K),{b:len(S[b]) for b in bins})
for o in bins[1:]:
    for nm,D in (('ADDED',S[n]-S[o]),('LOST',S[o]-S[n])):
        g=collections.defaultdict(list)
        for k,c,v in sorted(D):g[c,v,k.split('.')[0]].append(k.split('.',1)[1]+(' (raises)' if T[k][0] else ''))
        print(nm,'vs',o,len(D))
        for q in sorted(g):print('  ',*q,len(g[q]),g[q][:5])
